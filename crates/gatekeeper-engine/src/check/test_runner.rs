use super::build_shape::targets;
use super::machete::workspace;
use crate::config::{self, read_toml};
use crate::run::CheckCx as Cx;
use crate::{Result, graph, packs};
use gatekeeper_model::{Gate, PackId, Step};
use std::fs;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

#[derive(Default)]
struct Runs {
    plain: Vec<String>,
    nextest: bool,
    doc: bool,
}

fn commands(text: &str) -> impl Iterator<Item = Vec<&str>> {
    let parts = text.split(['\n', ';', '|', '&']);
    parts.map(|p| p.split_whitespace().collect())
}

fn read_runs(gates: &[Gate]) -> Runs {
    let mut runs = Runs::default();
    for gate in gates {
        let lines = gate.steps.iter().filter_map(|s| match s {
            Step::Run { run } => Some(run.clone()),
            Step::Tool { tool, args } => Some(format!("{tool} {}", args.join(" "))),
            Step::Check { .. } => None,
        });
        for line in lines.collect::<Vec<_>>() {
            for words in commands(&line) {
                let cargo_test = words.windows(2).any(|w| w == ["cargo", "test"]);
                runs.nextest |= words.windows(2).any(|w| w == ["nextest", "run"]);
                if cargo_test && words.contains(&"--doc") {
                    runs.doc = true;
                } else if cargo_test {
                    let file = match gate.id.pack {
                        PackId::Local => format!(".gatekeeper/gates/{}.toml", gate.id.name()),
                        _ => gate.id.to_string(),
                    };
                    runs.plain.push(format!(
                        "{file}: runs cargo test without --doc: run the tests with cargo nextest run and the doctests with cargo test --doc"
                    ));
                }
            }
        }
    }
    runs
}

fn gates(root: &Path) -> Result<Vec<Gate>> {
    if root.join(config::PATH).is_file() {
        packs::configured(&config::load(root)?, root)
    } else {
        packs::configured_packs([PackId::Rust], root)
    }
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    for e in entries {
        let path = e.path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

fn is_test_attr(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("#[") && (line.contains("test]") || line.contains("::test("))
}

const RUST_TAGS: [&str; 10] = [
    "",
    "rust",
    "no_run",
    "should_panic",
    "compile_fail",
    "test_harness",
    "edition2015",
    "edition2018",
    "edition2021",
    "edition2024",
];

fn runs_as_doctest(info: &str) -> bool {
    info.split([',', ' ', '\t'])
        .all(|tag| RUST_TAGS.contains(&tag.trim()))
}

fn has_doctest(text: &str) -> bool {
    let mut open = false;
    let docs = text.lines().filter_map(|l| {
        let l = l.trim_start();
        l.strip_prefix("///").or_else(|| l.strip_prefix("//!"))
    });
    for doc in docs {
        let Some(info) = doc.trim().strip_prefix("```") else {
            continue;
        };
        if open {
            open = false;
        } else if runs_as_doctest(info) {
            return true;
        } else {
            open = true;
        }
    }
    false
}

fn lib_src(root: &Path, manifest: &Table) -> Option<PathBuf> {
    let lib = manifest.get("lib");
    if lib.and_then(|l| l.get("doctest")).and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let path = lib.and_then(|l| l.get("path")).and_then(Value::as_str);
    let file = root.join(path.unwrap_or("src/lib.rs"));
    file.is_file().then(|| file.parent().map(Path::to_owned))?
}

/// The Rust tests run under `cargo nextest run`, never plain `cargo test`; a crate with a fenced Rust block in its library's doc comments has a gate running `cargo test --doc`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let runs = read_runs(&gates(cx.root)?);
    let mut out = runs.plain;
    let (dir, _) = workspace(cx);
    let (mut tested, mut doc_crates) = (false, Vec::new());
    for m in graph::cargo::read(&dir)? {
        let root = dir.join(&m.root);
        let manifest = read_toml(&root.join("Cargo.toml"))?;
        let mut files = Vec::new();
        rs_files(&root.join("src"), &mut files);
        let texts: Vec<String> = files.iter().flat_map(fs::read_to_string).collect();
        tested |= !targets(&root, &manifest).is_empty()
            || texts.iter().any(|t| t.lines().any(is_test_attr));
        let Some(src) = lib_src(&root, &manifest) else {
            continue;
        };
        let mut lib = Vec::new();
        rs_files(&src, &mut lib);
        let skip = |p: &PathBuf| p.ends_with("main.rs") || p.starts_with(src.join("bin"));
        let lib = lib.iter().filter(|p| !skip(p));
        if lib.flat_map(fs::read_to_string).any(|t| has_doctest(&t)) {
            doc_crates.push(m.name);
        }
    }
    if tested && !runs.nextest {
        out.push("the workspace has tests and no gate runs cargo nextest run: drop the repo's own test gate for the pack's rust/test, or run {tool:cargo-nextest} nextest run in it".into());
    }
    if !runs.doc {
        out.extend(doc_crates.iter().map(|c| format!("crate {c}: its doc comments hold a Rust code block and no gate runs cargo test --doc: drop the repo's own doctest gate for the pack's rust/doctest, or run cargo test --doc --workspace in a gate")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_counts_unless_it_is_ignore_text_or_another_language() {
        assert!(has_doctest("/// ```\n/// f();\n/// ```\n"));
        assert!(has_doctest("//! ```no_run\n//! f();\n//! ```\n"));
        assert!(!has_doctest("/// ```ignore\n/// f();\n/// ```\n"));
        assert!(!has_doctest("/// ```text\n/// ```\n/// ```toml\n/// ```\n"));
        assert!(has_doctest(
            "/// ```text\n/// x\n/// ```\n/// ```rust\n/// ```\n"
        ));
        assert!(!has_doctest("// ```\nfn f() {}\n"));
    }
}
