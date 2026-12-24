use crate::{Error, Result, check, fetch, fs, kept, refuse};
use gatekeeper_model::{Config, Gate, GateFile, GateId, PackFile, PackId, Platform, Step, is_name};
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/packs.rs"));
}

pub(crate) fn under(prefix: &str) -> impl Iterator<Item = (&'static str, &'static [u8])> + '_ {
    embedded::FILES
        .iter()
        .filter_map(move |(path, bytes)| Some((path.strip_prefix(prefix)?, *bytes)))
}

#[must_use]
pub(crate) fn text(path: &str) -> Option<&'static str> {
    let (_, bytes) = embedded::FILES.iter().find(|(p, _)| *p == path)?;
    std::str::from_utf8(bytes).ok()
}

pub(crate) fn data<T: DeserializeOwned>(path: &str, what: &str) -> Result<T> {
    parsed(what, text(path).unwrap_or_default())
}

pub(crate) fn tool_files() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    embedded::FILES.iter().filter_map(|(path, _)| {
        let (pack_dir, file) = path.split_once("/tools/")?;
        let name = file.strip_suffix(".toml")?;
        (!pack_dir.contains('/') && !name.contains('/')).then_some((name, *path, text(path)?))
    })
}

#[must_use]
pub(crate) fn tool_file(name: &str) -> Option<(&'static str, &'static str)> {
    tool_files()
        .find(|(n, _, _)| *n == name)
        .map(|(_, path, text)| (path, text))
}

pub(crate) fn lay(path: &Path, bytes: &[u8]) -> Result<()> {
    if std::fs::read(path).ok().as_deref() != Some(bytes) {
        fs::write(path, bytes)?;
    }
    let mode = std::fs::metadata(path).map(|m| m.permissions().mode());
    if bytes.starts_with(b"#!") && mode.is_ok_and(|m| m & 0o777 != 0o755) {
        fs::executable(path)?;
    }
    Ok(())
}

pub(crate) fn materialize(prefix: &str, dest: &Path) -> Result<()> {
    for (rel, bytes) in under(prefix) {
        lay(&dest.join(rel), bytes)?;
    }
    Ok(())
}

fn parsed<T: DeserializeOwned>(path: &str, text: &str) -> Result<T> {
    toml::from_str(text).map_err(|e| Error(format!("{path}: {e}")))
}

fn parse_gate(pack: PackId, path: &str, text: &str, meta: &PackFile) -> Result<Gate> {
    let file: GateFile = parsed(path, text)?;
    let gate = Gate::from_file(gate_id(pack, path)?, file, meta);
    let gate = gate.map_err(|e| Error(format!("{path}: {e}")))?;
    let names: Vec<&String> = gate.uploads.iter().map(|u| &u.name).collect();
    let bad = gate.uploads.iter().zip(1..).find(|(u, next)| {
        let mut later = names.iter().skip(*next);
        !is_name(&u.name) || later.any(|n| **n == u.name) || u.paths.is_empty()
    });
    refuse(bad, |(u, _)| {
        format!(
            "{path}: [[upload]] `{}` needs a unique name of lowercase letters, digits and dashes, and paths",
            u.name
        )
    })?;
    let unknown = |tool: &&str| tool_file(tool).is_none();
    let bad = gate.steps.iter().find_map(|step| match step {
        Step::Check { check } => {
            let known = check::RUN.iter().any(|(n, _)| n == check);
            (!known).then(|| format!("no built-in check `{check}`"))
        }
        Step::Tool { tool, .. } => {
            unknown(&tool.as_str()).then(|| format!("no pinned tool `{tool}`"))
        }
        Step::Run { run } => {
            let tool = fetch::named_in(run).find(unknown)?;
            Some(format!("{{tool:{tool}}} is no pinned tool"))
        }
    });
    refuse(bad, |why| format!("{path}: {why}"))?;
    Ok(gate)
}

fn gate_id(pack: PackId, path: &str) -> Result<GateId> {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    GateId::new(pack, stem).ok_or_else(|| Error(format!("{path}: `{stem}` is not a gate name")))
}

pub(crate) fn pack_file(pack: PackId) -> Result<PackFile> {
    let meta = format!("{pack}/pack.toml");
    let file = text(&meta).ok_or_else(|| Error(format!("no pack `{pack}`")))?;
    parsed(&meta, file)
}

pub(crate) fn pack_gates(pack: PackId) -> Result<Vec<Gate>> {
    let meta = pack_file(pack)?;
    let prefix = format!("{pack}/gates/");
    let files = under(&prefix).map(|(rel, _)| rel);
    let files = files.filter(|rel| !rel.contains('/') && fs::has_ext(Path::new(rel), "toml"));
    let gates = files.map(|rel| {
        let path = format!("{prefix}{rel}");
        parse_gate(pack, &path, text(&path).unwrap_or_default(), &meta)
    });
    gates.collect()
}

pub(crate) fn local_gates(root: &Path) -> Result<Vec<Gate>> {
    let meta = PackFile {
        about: "the repo's own gates".into(),
        platform: Platform::Linux,
        setup: BTreeSet::new(),
    };
    let paths = fs::named(&root.join(".gatekeeper/gates"), "toml");
    let gates = paths.iter().map(|path| {
        let shown = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
        parse_gate(PackId::Local, &shown, &fs::read(path)?, &meta)
    });
    let gates: Vec<Gate> = gates.collect::<Result<_>>()?;
    let mut held = gates.iter().flat_map(|gate| {
        let laws = gate.law.iter().flat_map(|l| &l.holds);
        laws.map(move |glob| (gate.id.name(), glob))
    });
    let git = root.join(".git");
    let loose = held.find(|(_, glob)| kept::matching(root, glob, &git).is_empty());
    refuse(loose, |(name, glob)| {
        format!(".gatekeeper/gates/{name}.toml: [law] holds `{glob}`, which matches no file")
    })?;
    Ok(gates)
}

/// # Errors
pub fn configured(config: &Config, root: &Path) -> Result<Vec<Gate>> {
    refuse(config.packs.get(&PackId::Local), |local| {
        format!("`{local}` is not a pack to list: .gatekeeper/gates/ is always read")
    })?;
    configured_packs(config.packs.iter().copied(), config, root)
}

const PROPTEST: [&str; 2] = ["proptest", "proptest-nightly"];

fn proptest(mut gate: Gate, config: &Config) -> Option<Gate> {
    if gate.id.pack != PackId::Rust || !PROPTEST.contains(&gate.id.name()) {
        return Some(gate);
    }
    gate.paths.clone_from(&config.rust.proptest.as_ref()?.paths);
    Some(gate)
}

pub(crate) fn configured_packs(
    packs: impl IntoIterator<Item = PackId>,
    config: &Config,
    root: &Path,
) -> Result<Vec<Gate>> {
    let local = local_gates(root)?;
    let mut gates = Vec::new();
    for pack in packs {
        let own = pack_gates(pack)?
            .into_iter()
            .filter_map(|g| proptest(g, config));
        gates.extend(own.filter(|g| !local.iter().any(|l| l.id.name() == g.id.name())));
    }
    gates.extend(local);
    Ok(gates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gatekeeper-packs-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        dir
    }

    fn set_past_mtime(path: &Path) -> SystemTime {
        let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        fs::File::options()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(past)
            .expect("set_modified");
        fs::metadata(path)
            .expect("metadata")
            .modified()
            .expect("mtime")
    }

    #[test]
    fn bug_393_materialize_twice_leaves_unchanged_mtime_alone() {
        let dir = scratch("unchanged-mtime");
        materialize("rust/files/", &dir).expect("first materialize");
        let clippy = dir.join("clippy.toml");
        let before = set_past_mtime(&clippy);

        materialize("rust/files/", &dir).expect("second materialize");

        let after = fs::metadata(&clippy)
            .expect("metadata")
            .modified()
            .expect("mtime");
        assert_eq!(after, before);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn materialize_rewrites_changed_file() {
        let dir = scratch("rewrites-changed");
        materialize("rust/files/", &dir).expect("first materialize");
        let clippy = dir.join("clippy.toml");
        let expected = fs::read(&clippy).expect("expected bytes");
        fs::write(&clippy, b"stale = true\n").expect("corrupt");
        let before = set_past_mtime(&clippy);

        materialize("rust/files/", &dir).expect("second materialize");

        assert_eq!(fs::read(&clippy).expect("rewritten bytes"), expected);
        let after = fs::metadata(&clippy)
            .expect("metadata")
            .modified()
            .expect("mtime");
        assert_ne!(after, before);
        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn lay_keeps_script_mtime_and_restores_exec_mode() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = scratch("script-mode");
        let script = dir.join("run.sh");
        let bytes = b"#!/bin/sh\necho ok\n";

        lay(&script, bytes).expect("first lay");
        assert_eq!(
            fs::metadata(&script).expect("meta").permissions().mode() & 0o777,
            0o755
        );
        let before = set_past_mtime(&script);

        lay(&script, bytes).expect("second lay");
        assert_eq!(
            fs::metadata(&script)
                .expect("meta")
                .modified()
                .expect("mtime"),
            before
        );

        fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).expect("chmod 644");
        lay(&script, bytes).expect("third lay restores mode");
        assert_eq!(
            fs::metadata(&script).expect("meta").permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(
            fs::metadata(&script)
                .expect("meta")
                .modified()
                .expect("mtime"),
            before
        );
        fs::remove_dir_all(&dir).ok();
    }
}
