use crate::{Error, Result, check, fetch, kept};
use gatekeeper_model::{Config, Gate, GateFile, GateId, PackFile, PackId, Platform, Step, is_name};
use std::collections::BTreeSet;
use std::fs;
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
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::at(dir, e))?;
    }
    fs::write(path, bytes).map_err(|e| Error::at(path, e))?;
    #[cfg(unix)]
    if bytes.starts_with(b"#!") {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(path, mode).map_err(|e| Error::at(path, e))?;
    }
    Ok(())
}

pub(crate) fn materialize(prefix: &str, dest: &Path) -> Result<()> {
    for (rel, bytes) in under(prefix) {
        lay(&dest.join(rel), bytes)?;
    }
    Ok(())
}

fn parse_gate(id: GateId, path: &str, text: &str, pack: &PackFile) -> Result<Gate> {
    let file: GateFile = toml::from_str(text).map_err(|e| Error(format!("{path}: {e}")))?;
    let gate = Gate::from_file(id, file, pack).map_err(|e| Error(format!("{path}: {e}")))?;
    if gate.law.as_ref().is_some_and(|l| l.holds.is_empty()) {
        return Err(Error(format!(
            "{path}: [law] needs `holds`: the files the law's proof lives in"
        )));
    }
    for (i, upload) in gate.uploads.iter().enumerate() {
        let twice = gate
            .uploads
            .iter()
            .skip(i + 1)
            .any(|u| u.name == upload.name);
        if !is_name(&upload.name) || twice || upload.paths.is_empty() {
            return Err(Error(format!(
                "{path}: [[upload]] `{}` needs a unique name of lowercase letters, digits and dashes, and paths",
                upload.name
            )));
        }
    }
    for step in &gate.steps {
        match step {
            Step::Check { check } if !check::NAMES.contains(&check.as_str()) => {
                return Err(Error(format!("{path}: no built-in check `{check}`")));
            }
            Step::Tool { tool, .. } if tool_file(tool).is_none() => {
                return Err(Error(format!("{path}: no pinned tool `{tool}`")));
            }
            Step::Run { run } => {
                if let Some(tool) = fetch::named_in(run).find(|t| tool_file(t).is_none()) {
                    return Err(Error(format!("{path}: {{tool:{tool}}} is no pinned tool")));
                }
            }
            _ => {}
        }
    }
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
    toml::from_str(file).map_err(|e| Error(format!("{meta}: {e}")))
}

pub(crate) fn pack_gates(pack: PackId) -> Result<Vec<Gate>> {
    let pack_file = pack_file(pack)?;
    let prefix = format!("{pack}/gates/");
    under(&prefix)
        .filter(|(rel, _)| {
            !rel.contains('/') && Path::new(rel).extension().is_some_and(|x| x == "toml")
        })
        .map(|(rel, bytes)| {
            let path = format!("{prefix}{rel}");
            let text = std::str::from_utf8(bytes).map_err(|e| Error(format!("{path}: {e}")))?;
            parse_gate(gate_id(pack, rel)?, &path, text, &pack_file)
        })
        .collect()
}

pub(crate) fn local_gates(root: &Path) -> Result<Vec<Gate>> {
    let dir = root.join(".gatekeeper/gates");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let pack = PackFile {
        about: "the repo's own gates".into(),
        platform: Platform::Linux,
        setup: BTreeSet::new(),
    };
    let mut paths: Vec<_> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    paths.sort();
    let gates: Vec<Gate> = paths
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|e| Error::at(path, e))?;
            let shown = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
            parse_gate(gate_id(PackId::Local, &shown)?, &shown, &text, &pack)
        })
        .collect::<Result<_>>()?;
    for gate in &gates {
        for glob in gate.law.iter().flat_map(|l| &l.holds) {
            let dir = glob.dir();
            let mut found = Vec::new();
            kept::walk(&root.join(&dir), &dir, &root.join(".git"), &mut found)?;
            if !found.iter().any(|f| glob.matches(f)) {
                return Err(Error(format!(
                    ".gatekeeper/gates/{}.toml: [law] holds `{glob}`, which matches no file",
                    gate.id.name()
                )));
            }
        }
    }
    Ok(gates)
}

/// # Errors
pub fn configured(config: &Config, root: &Path) -> Result<Vec<Gate>> {
    if config.packs.contains(&PackId::Local) {
        return Err(Error(
            "`local` is not a pack to list: .gatekeeper/gates/ is always read".into(),
        ));
    }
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
