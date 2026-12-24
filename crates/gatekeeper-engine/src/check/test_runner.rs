use super::build_shape::targets;
use super::machete::workspace;
use crate::run::CheckCx as Cx;
use crate::{Result, fs, graph, packs};
use gatekeeper_model::{Gate, PackId, Step};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Runs {
    plain: Vec<String>,
    nextest: bool,
    doc: bool,
}

pub(crate) fn commands(text: &str) -> impl Iterator<Item = Vec<&str>> {
    let parts = text.split(['\n', ';', '|', '&']);
    parts.map(|p| p.split_whitespace().collect())
}

pub(crate) fn run_lines(gate: &Gate) -> Vec<String> {
    let lines = gate.steps.iter().filter_map(|s| match s {
        Step::Run { run } => Some(run.clone()),
        Step::Tool { tool, args } => Some(format!("{tool} {}", args.join(" "))),
        Step::Check { .. } => None,
    });
    lines.collect()
}

impl Runs {
    fn scan(&mut self, at: &str, words: &[&str]) {
        let cargo_test = words.windows(2).any(|w| w == ["cargo", "test"]);
        self.nextest |= words.windows(2).any(|w| w == ["nextest", "run"]);
        if cargo_test && words.contains(&"--doc") {
            self.doc = true;
        } else if cargo_test {
            self.plain.push(format!(
                "{at}: runs cargo test without --doc: run the tests with cargo nextest run and the doctests with cargo test --doc"
            ));
        }
    }
}

pub(crate) fn script<'a>(root: &Path, words: &[&'a str]) -> Option<(&'a str, String)> {
    let mut rest = words.iter().skip_while(|w| w.contains('='));
    let first = rest.next()?;
    let path = match *first {
        "bash" | "sh" | "zsh" | "source" | "." => rest.next()?,
        w => w,
    };
    let path = path.trim_start_matches("./");
    let local =
        path.contains('/') && !path.starts_with(['/', '~', '-', '.']) && !path.contains(['$', '{']);
    let file = root.join(path).canonicalize().ok()?;
    let inside = file.starts_with(root.canonicalize().ok()?);
    let text = fs::read(&file).ok().filter(|_| local && inside)?;
    Some((path, text))
}

pub(crate) fn code(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.lines();
    lines.filter(|l| !l.trim_start().starts_with('#'))
}

pub(crate) fn find_command<'a>(
    root: &Path,
    lines: impl Iterator<Item = &'a str>,
    hit: impl Fn(&[&str]) -> Option<String>,
) -> Option<String> {
    let find = |text: &str| code(text).flat_map(commands).find_map(|w| hit(&w));
    let mut each = lines.flat_map(commands);
    each.find_map(|w| hit(&w).or_else(|| find(&script(root, &w)?.1)))
}

fn read_runs(root: &Path, gates: &[Gate]) -> Runs {
    let mut runs = Runs::default();
    for gate in gates {
        let file = match gate.id.pack {
            PackId::Local => format!(".gatekeeper/gates/{}.toml", gate.id.name()),
            _ => gate.id.to_string(),
        };
        let lines = run_lines(gate);
        for words in lines.iter().flat_map(|l| commands(l)) {
            runs.scan(&file, &words);
            let Some((path, text)) = script(root, &words) else {
                continue;
            };
            for (l, n) in text.lines().zip(1..) {
                commands(l).for_each(|w| runs.scan(&format!("{path}:{n}"), &w));
            }
        }
    }
    runs
}

fn gates(cx: &Cx) -> Result<Vec<Gate>> {
    if cx.config.packs.is_empty() {
        packs::configured_packs([PackId::Rust], cx.config, cx.root)
    } else {
        packs::configured(cx.config, cx.root)
    }
}

fn rs_files(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let each = entries.map(|e| e.path()).flat_map(|path| {
        if path.is_dir() {
            return rs_files(&path);
        }
        let file = fs::has_ext(&path, "rs").then_some(path);
        file.into_iter().collect()
    });
    each.collect()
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

fn lib_src(root: &Path, manifest: &Value) -> Option<PathBuf> {
    if manifest.pointer("/lib/doctest") == Some(&Value::Bool(false)) {
        return None;
    }
    let path = manifest.pointer("/lib/path").and_then(Value::as_str);
    let file = root.join(path.unwrap_or("src/lib.rs"));
    file.is_file().then(|| file.parent().map(Path::to_owned))?
}

/// The Rust tests run under `cargo nextest run`, never plain `cargo test`; a crate with a fenced Rust block in its library's doc comments has a gate running `cargo test --doc`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let runs = read_runs(cx.root, &gates(cx)?);
    let mut out = runs.plain;
    let (dir, _) = workspace(cx);
    let (mut tested, mut doc_crates) = (false, Vec::new());
    for m in graph::cargo::read(&dir)? {
        let root = dir.join(&m.root);
        let manifest = fs::toml(&root.join("Cargo.toml"))?;
        let mut files = rs_files(&root.join("src")).into_iter();
        tested |= !targets(&root, &manifest).is_empty()
            || files.any(|f| fs::text(&f).lines().any(is_test_attr));
        let Some(src) = lib_src(&root, &manifest) else {
            continue;
        };
        let lib = rs_files(&src).into_iter();
        let mut lib = lib.filter(|p| !p.ends_with("main.rs") && !p.starts_with(src.join("bin")));
        if lib.any(|f| has_doctest(&fs::text(&f))) {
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
