use super::judge;
use crate::baseline::Written;
use crate::{Error, Result, fs};
use gatekeeper_model::{Counted, Date};
use serde_json::Value;
use std::fmt::Display;
use std::path::Path;
use std::str::FromStr;

pub(crate) fn ceiling<T: FromStr<Err: Display>>(file: &Value) -> std::result::Result<T, String> {
    let value = file.get("ceiling").map(ToString::to_string);
    let ceiling = value.unwrap_or_default().parse();
    ceiling.map_err(|e: T::Err| e.to_string())
}

pub(crate) fn read<T>(root: &Path, dir: &str) -> Result<Vec<(String, T)>>
where
    T: FromStr<Err: Display>,
{
    read_as(root, dir, ceiling)
}

pub(crate) fn read_as<T>(
    root: &Path,
    dir: &str,
    parse: impl Fn(&Value) -> std::result::Result<T, String>,
) -> Result<Vec<(String, T)>> {
    let files = fs::named(&root.join(dir), "toml").into_iter();
    let each = files.map(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let at = format!("{dir}/{name}");
        match parse(&fs::toml(&path)?) {
            Ok(c) => Ok((at, c)),
            Err(e) => Err(Error(format!("{at}: {e}"))),
        }
    });
    each.collect()
}

pub(crate) fn lowest<T: Ord>(files: &[(String, T)]) -> Option<&(String, T)> {
    files.iter().min_by(|a, b| a.1.cmp(&b.1))
}

pub(crate) fn top(root: &Path, c: &Counted) -> Result<(Option<u32>, String)> {
    let files = read::<u32>(root, &c.name.dir())?;
    let top = lowest(&files).map(|(_, n)| *n);
    let said = top.map_or_else(|| "none".to_owned(), |n| n.to_string());
    Ok((top, format!("ceiling {said}")))
}

pub(crate) fn held(root: &Path, counts: &[Counted]) -> Result<(Vec<String>, Vec<String>)> {
    let (mut found, mut notes) = (Vec::new(), Vec::new());
    for c in counts {
        let (lowest, ceiling) = top(root, c)?;
        found.extend(judge::ceiling(c, lowest));
        notes.push(format!("{} {} {} / {ceiling}", c.name, c.n, c.unit));
    }
    Ok((found, notes))
}

pub(crate) fn broken<T: Ord + Display>(
    files: &[(String, T)],
    changes: &[(String, String)],
    hint: &str,
) -> Vec<(String, String)> {
    let edits = changes.iter().filter(|(status, _)| status != "A");
    let edits = edits.map(|(_, p)| {
        let why = "a ceiling file is never edited or deleted; lower it with a new file";
        (p.clone(), format!("{why}{hint}"))
    });
    let mut out: Vec<_> = edits.collect();
    let added = |p: &String| changes.iter().any(|(status, a)| status == "A" && a == p);
    let (new, old): (Vec<_>, Vec<_>) = files.iter().partition(|(p, _)| added(p));
    if let Some(b) = old.iter().map(|(_, c)| c).min() {
        out.extend(new.iter().filter(|(_, c)| c >= b).map(|(p, c)| {
            let why = format!("ceiling {c} is not under the base's ceiling {b}");
            (p.clone(), format!("{why}: a ceiling only falls"))
        }));
    }
    out
}

pub(crate) fn write<T>(
    root: &Path,
    named: (&str, &str),
    today: Date,
    (fits, stem): (T, impl Display),
) -> Result<Written>
where
    T: FromStr<Err: Display> + Ord + Display,
{
    let files = read::<T>(root, named.0)?;
    let text = format!("ceiling = {fits}\n");
    add(root, named, &files, (fits, format!("{today}-{stem}"), text))
}

pub(crate) fn add<T: Ord + Display>(
    root: &Path,
    (dir, what): (&str, &str),
    files: &[(String, T)],
    (fits, stem, text): (T, String, String),
) -> Result<Written> {
    let path = root.join(dir);
    let note = match lowest(files) {
        Some((at, c)) if fits >= *c => {
            let note = format!("{what} fits {fits}, the ceiling is {c} ({at}): nothing written");
            return Ok(Written::note(path, note));
        }
        Some((_, c)) => format!("ceiling {fits} (was {c})"),
        None => format!("ceiling {fits} (the first)"),
    };
    let file = path.join(format!("{stem}.toml"));
    fs::write(&file, text)?;
    Ok(Written {
        lines: 1,
        ..Written::note(file, note)
    })
}

pub(crate) fn ceilings(
    root: &Path,
    today: Date,
    measured: &[Counted],
    none: &str,
) -> Result<Written> {
    let each = measured.iter().map(|c| {
        let fits = judge::fits(c.n, c.step);
        let named = (&*c.name.dir(), &*c.name.to_string());
        write(root, named, today, (fits, fits))
    });
    let each = each.collect::<Result<_>>()?;
    Ok(Written::join(root, "ci/ratchet", each, none))
}

#[cfg(test)]
mod tests;
