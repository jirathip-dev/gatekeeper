use crate::{Error, Result, fs};
use gatekeeper_model::{Gate, Glob, Kept, Report};
use std::collections::BTreeSet;
use std::fs::DirEntry;
use std::path::Path;

pub(crate) fn matching(root: &Path, glob: &Glob, skip: &Path) -> Vec<String> {
    let regular = |e: &DirEntry| e.file_type().is_ok_and(|t| t.is_dir() || t.is_file());
    let mut found = fs::walk(root, &glob.dir(), &|e, _| e.path() != skip && regular(e));
    found.retain(|p| glob.matches(p));
    found
}

pub(crate) fn collect(gate: &Gate, root: &Path, out: &Path) -> Result<Vec<Kept>> {
    let mut kept = Vec::new();
    for upload in &gate.uploads {
        let dest = out.join("files").join(&upload.name);
        fs::remove_dir(&dest)?;
        let globs = upload.paths.iter();
        let files: BTreeSet<String> = globs.flat_map(|g| matching(root, g, out)).collect();
        for file in &files {
            let (from, to) = (root.join(file), dest.join(file));
            fs::dir(to.parent().unwrap_or(&dest))?;
            std::fs::hard_link(&from, &to).or_else(|_| fs::copy(&from, &to))?;
        }
        kept.push(Kept {
            name: upload.name.clone(),
            files: files.into_iter().collect(),
        });
    }
    Ok(kept)
}

fn of_leg(name: &str, leg: &str) -> bool {
    let index = name.strip_prefix(&format!("gates-{leg}-"));
    name == format!("gates-{leg}")
        || index.is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn receive(reports: &Path, leg: &str, root: &Path) -> Result<bool> {
    let mut gates = Vec::new();
    for entry in std::fs::read_dir(reports).map_err(|e| Error::at(reports, e))? {
        let dir = entry.map_err(|e| Error::at(reports, e))?.path();
        if !of_leg(&dir.file_name().unwrap_or_default().to_string_lossy(), leg) {
            continue;
        }
        let path = dir.join("report.json");
        if !path.is_file() {
            return Ok(false);
        }
        let report: Report = fs::json(&path)?;
        let files = dir.join("files");
        let found = report.jobs.into_iter().flat_map(|j| j.gates);
        gates.extend(found.map(|g| (files.clone(), g)));
    }
    if gates.is_empty() || gates.iter().any(|(_, g)| g.outcome.fails()) {
        return Ok(false);
    }
    for (files, gate) in &gates {
        for kept in &gate.kept {
            for file in &kept.files {
                fs::copy(&files.join(&kept.name).join(file), &root.join(file))?;
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
