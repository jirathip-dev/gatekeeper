use crate::run::CheckCx as Cx;
use crate::{Result, fs, packs, runner};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const PREFIX: &str = "rust/files/bans/";
const HEAD: &str = "[package]\nname = \"gatekeeper-bans\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\
                    publish = false\n\n[lints]\nworkspace = true\n\n";

fn manifest(cx: &Cx) -> Result<String> {
    let repo = fs::toml(&cx.root.join(&cx.config.rust.manifest))?;
    let lints = repo.pointer("/workspace/lints").or(repo.get("lints"));
    let lints = lints.cloned().unwrap_or_else(|| json!({}));
    let lints = toml::to_string(&json!({"workspace": {"lints": lints}}))?;
    Ok(format!("{HEAD}{lints}"))
}

fn refused(stdout: &str) -> BTreeSet<(String, String)> {
    let message = |v: Value| -> Option<Vec<(String, String)>> {
        let code = v.pointer("/message/code/code")?.as_str()?;
        let code = code.strip_prefix("clippy::").unwrap_or(code);
        let spans = v.pointer("/message/spans")?.as_array()?.iter();
        let files = spans.filter_map(|s| s.get("file_name")?.as_str());
        Some(files.map(|f| (f.to_owned(), code.to_owned())).collect())
    };
    let lines = stdout.lines().filter_map(|l| serde_json::from_str(l).ok());
    lines.filter_map(message).flatten().collect()
}

/// Each banned-API file is refused by clippy under the repo's own lints and toolchain, in one call.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let src = cx.scratch.join("src");
    fs::write(&cx.scratch.join("Cargo.toml"), manifest(cx)?)?;
    packs::materialize(PREFIX, &src)?;
    let lints: Vec<&str> = packs::under(PREFIX)
        .filter_map(|(rel, _)| rel.strip_suffix(".rs"))
        .collect();
    let lib = format!("pub mod {};\n", lints.join(";\npub mod "));
    fs::write(&src.join("lib.rs"), lib)?;
    let args = ["clippy", "--quiet", "--message-format=json"];
    let out = cx.programs.capture("cargo", &args, (cx.scratch, &[]))?;
    let hits = refused(&runner::stdout(&out));
    let mut findings: Vec<String> = lints
        .iter()
        .filter(|l| !hits.contains(&(format!("src/{l}.rs"), (**l).to_owned())))
        .map(|l| {
            format!("{PREFIX}{l}.rs: clippy did not refuse it: the repo's lints let `{l}` through")
        })
        .collect();
    if !findings.is_empty() {
        findings.push(runner::stderr(&out));
    }
    Ok(findings)
}
