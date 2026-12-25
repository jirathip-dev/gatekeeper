use crate::programs::Programs;
use crate::{Error, Result};
use gatekeeper_model::{Millis, TestFile};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::path::Path;
use std::time::Duration;

/// # Errors
pub fn list(
    (root, programs): (&Path, &dyn Programs),
    config: &str,
    changed: Option<&str>,
) -> Result<BTreeSet<TestFile>> {
    let bin = root.join("node_modules/.bin/vitest");
    if !bin.exists() {
        return Err(Error(format!(
            "{}: no vitest: [ts] install must install the repo's vitest",
            bin.display()
        )));
    }
    let mut args = vec!["list", "--filesOnly", "--json", "--passWithNoTests"];
    args.extend(["--config", config]);
    args.extend(changed.iter().flat_map(|base| ["--changed", base]));
    let out = programs.ok(&bin.to_string_lossy(), &args, root)?;
    let bad = |e: &dyn Display| Error(format!("vitest {}: not a JSON list: {e}", args.join(" ")));
    let listed: Vec<Value> = serde_json::from_str(&out).map_err(|e| bad(&e))?;
    let relative = relative(root)?;
    let files = listed.iter().map(|l| l.get("file")?.as_str());
    let files = files.map(|f| Ok(relative(f.ok_or_else(|| bad(&"an entry without `file`"))?)));
    files.collect()
}

fn relative(root: &Path) -> Result<impl Fn(&str) -> TestFile> {
    let canonical = root.canonicalize().map_err(|e| Error::at(root, e))?;
    Ok(move |file: &str| {
        let path = Path::new(file);
        let rel = path
            .strip_prefix(&canonical)
            .or_else(|_| path.strip_prefix(root));
        TestFile(rel.unwrap_or(path).to_string_lossy().into_owned())
    })
}

/// # Errors
pub fn times(root: &Path, path: &Path) -> Result<BTreeMap<TestFile, Millis>> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(BTreeMap::new());
    };
    let bad = |e: &dyn Display| Error(format!("{}: not vitest's JSON report: {e}", path.display()));
    let report: Value = serde_json::from_str(&text).map_err(|e| bad(&e))?;
    let relative = relative(root)?;
    let files = report.get("testResults").and_then(Value::as_array);
    let files = files.ok_or_else(|| bad(&"no `testResults`"))?.iter();
    let timed = files.map(|r| {
        let ms = |key: &str| r.get(key)?.as_f64();
        let took = ms("endTime")
            .zip(ms("startTime"))
            .map(|(to, from)| to - from);
        let name = r.get("name").and_then(Value::as_str);
        let (name, took) = name
            .zip(took)
            .ok_or_else(|| bad(&"a file without its times"))?;
        let took = Duration::try_from_secs_f64(took / 1000.0);
        Ok((relative(name), took.unwrap_or_default().into()))
    });
    timed.collect()
}

#[cfg(test)]
mod tests;
