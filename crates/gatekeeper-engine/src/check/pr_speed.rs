use super::test_runner::{commands, run_lines, script};
use crate::Result;
use crate::packs::local_gates;
use crate::run::CheckCx as Cx;
use gatekeeper_model::{Gate, SpeedRule, When};
use std::fs;
use std::path::Path;

const TEST_RUNNERS: [&str; 4] = ["cargo", "nextest", "vitest", "playwright"];
const BROWSER_MARKERS: [&str; 4] = ["playwright", "chrome.sh", "webkit.sh", "ui-audit"];
const MAX_PR_BUDGET_SECS: u32 = 600;
const BUILDS: [&str; 4] = ["build", "test", "nextest", "run"];
const NON_BUILDS: [&str; 9] = [
    "bench", "c", "check", "clean", "clippy", "d", "doc", "fix", "rustdoc",
];

fn builds(args: &[&str]) -> bool {
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        if ["--config", "--color", "-Z", "-C"].contains(&arg) {
            args.next();
        } else if !arg.starts_with(['+', '-']) {
            let decided = NON_BUILDS.contains(&arg) || arg.contains("cargo");
            return !decided && (BUILDS.contains(&arg) || args.any(|a| BUILDS.contains(a)));
        }
    }
    false
}

fn release(words: &[&str]) -> bool {
    let mut rest = words.iter();
    let mut cargo_builds = false;
    while let Some(w) = rest.next() {
        cargo_builds |= w.contains("cargo") && builds(rest.as_slice());
    }
    let profile = words.contains(&"--release")
        || words.contains(&"--profile=release")
        || words.windows(2).any(|w| w == ["--profile", "release"]);
    cargo_builds && profile
}

fn toolchain(line: &str, words: &[&str]) -> bool {
    line.contains("RUSTUP_TOOLCHAIN=")
        || words
            .windows(2)
            .any(|w| matches!(w, [c, t] if c.contains("cargo") && t.starts_with('+')))
}

fn bare_npm_ci(line: &str, words: &[&str]) -> bool {
    let hashed = ["sha256sum", "shasum", "hashFiles", "md5sum"];
    words.windows(2).any(|w| w == ["npm", "ci"]) && !hashed.iter().any(|h| line.contains(h))
}

fn coverage_cmd(words: &[&str]) -> bool {
    words.iter().any(|w| {
        w.contains("llvm-cov")
            || w.contains("tarpaulin")
            || *w == "--coverage"
            || w.starts_with("--coverage=")
    })
}

fn runs_coverage(root: &Path, gate: &Gate, lines: &[String]) -> bool {
    if gate.coverage.is_some() {
        return true;
    }
    for line in lines {
        for words in commands(line) {
            if coverage_cmd(&words) {
                return true;
            }
            if let Some((_, text)) = script(root, &words) {
                let found = text
                    .lines()
                    .filter(|l| !l.trim_start().starts_with('#'))
                    .flat_map(commands)
                    .any(|w| coverage_cmd(&w));
                if found {
                    return true;
                }
            }
        }
    }
    false
}

fn is_browser(lines: &[String]) -> bool {
    lines.iter().flat_map(|l| commands(l)).any(|words| {
        words
            .iter()
            .any(|w| BROWSER_MARKERS.iter().any(|m| w.contains(m)))
    })
}

fn broad_browser_path(glob: &str) -> bool {
    let g = glob.trim_start_matches("./");
    matches!(g, "**" | "**/*" | "*" | "crates/**" | "crates/*") || g.starts_with("**/")
}

fn broad_browser_paths(gate: &Gate) -> bool {
    (gate.paths.is_empty() && gate.projects.is_empty())
        || gate
            .paths
            .iter()
            .map(ToString::to_string)
            .any(|g| broad_browser_path(&g))
}

fn hits(root: &Path, gate: &Gate, lines: &[String], budget: u32) -> Vec<SpeedRule> {
    let words = || lines.iter().flat_map(|l| commands(l).map(move |w| (l, w)));
    let mut found = Vec::new();
    if words().any(|(_, w)| release(&w)) {
        found.push(SpeedRule::Release);
    }
    if words().any(|(l, w)| toolchain(l, &w)) {
        found.push(SpeedRule::Toolchain);
    }
    let tests = words().any(|(_, w)| w.iter().any(|w| TEST_RUNNERS.iter().any(|t| w.contains(t))));
    let docs = |g: &String| g.starts_with("docs/") || g.contains("/docs/");
    if tests && gate.paths.iter().map(ToString::to_string).any(|g| docs(&g)) {
        found.push(SpeedRule::DocsPaths);
    }
    if words().any(|(l, w)| bare_npm_ci(l, &w)) {
        found.push(SpeedRule::NpmCi);
    }
    if runs_coverage(root, gate, lines) {
        found.push(SpeedRule::Coverage);
    }
    if budget > MAX_PR_BUDGET_SECS {
        found.push(SpeedRule::MaxBudget);
    }
    found
}

fn finding(rule: SpeedRule, budget: u32) -> Option<String> {
    let text = match rule {
        SpeedRule::Release => {
            "a cargo release build on the PR head: move perf, soak and release builds to when = \"nightly\"".into()
        }
        SpeedRule::Toolchain => {
            "a second toolchain (RUSTUP_TOOLCHAIN= or cargo +<toolchain>) on the PR head: move secondary toolchains (stable, msrv) to when = \"nightly\" or post-merge".into()
        }
        SpeedRule::DocsPaths => {
            "a docs/ glob in paths of a gate that runs tests: a docs change reruns them: drop the docs glob from paths".into()
        }
        SpeedRule::Coverage => {
            "coverage on the PR head (llvm-cov, tarpaulin, --coverage or [coverage]): move coverage gates to when = \"nightly\"".into()
        }
        SpeedRule::MaxBudget => format!(
            "budget_secs is {budget}s, over the {MAX_PR_BUDGET_SECS}s PR-head cap: trim or shard the gate, or move it to when = \"nightly\""
        ),
        SpeedRule::NpmCi | SpeedRule::BrowserScope | SpeedRule::PipelineTests => return None,
    };
    Some(text)
}

fn pipeline_triggers(table: &toml::Table) -> bool {
    match table.get("on") {
        Some(toml::Value::String(s)) => matches!(s.as_str(), "head" | "merge"),
        Some(toml::Value::Array(arr)) => arr
            .iter()
            .filter_map(toml::Value::as_str)
            .any(|s| matches!(s, "head" | "merge")),
        _ => false,
    }
}

fn is_gatekeeper_cmd(words: &[&str]) -> bool {
    let mut rest = words.iter().skip_while(|w| w.contains('='));
    let Some(first) = rest.next() else {
        return false;
    };
    let cmd = match *first {
        "bash" | "sh" | "zsh" | "exec" => rest.next().copied().unwrap_or(""),
        w => w,
    };
    let cmd = cmd.trim_matches(['"', '\'']);
    cmd == "gatekeeper" || cmd.ends_with("/gatekeeper") || cmd.ends_with(".gatekeeper/run")
}

fn pipeline_pair_hit(words: &[&str]) -> Option<&'static str> {
    const PAIRS: [(&str, &str, &str); 7] = [
        ("cargo", "test", "cargo test"),
        ("cargo", "nextest", "cargo nextest"),
        ("cargo", "clippy", "cargo clippy"),
        ("cargo", "bench", "cargo bench"),
        ("npm", "test", "npm test"),
        ("pnpm", "test", "pnpm test"),
        ("swift", "test", "swift test"),
    ];
    for w in words.windows(2) {
        let [first, second] = w else {
            continue;
        };
        let head = first.trim_matches(['"', '\'']);
        let base = head.rsplit('/').next().unwrap_or(head);
        for (a, b, label) in PAIRS {
            if base == a && *second == b {
                return Some(label);
            }
        }
    }
    None
}

fn pipeline_cmd_hit(words: &[&str]) -> Option<&'static str> {
    if let Some(hit) = pipeline_pair_hit(words) {
        return Some(hit);
    }
    if is_gatekeeper_cmd(words) {
        return Some("gatekeeper");
    }
    if words.iter().any(|w| matches!(*w, "npm" | "pnpm"))
        && words.iter().any(|w| *w == "test" || w.starts_with("test:"))
    {
        return Some(if words.contains(&"pnpm") {
            "pnpm test"
        } else {
            "npm test"
        });
    }
    for raw in words {
        let w = raw.trim_matches(['"', '\'']);
        for tok in ["vitest", "playwright", "llvm-cov", "tarpaulin"] {
            if w.contains(tok) {
                return Some(tok);
            }
        }
        let base = w.rsplit('/').next().unwrap_or(w);
        if base == "bench" || base.starts_with("bench-") || base.starts_with("bench.") {
            return Some("bench");
        }
    }
    None
}

fn pipeline_test_hit(root: &Path, table: &toml::Table) -> Option<&'static str> {
    let steps = table.get("step").and_then(toml::Value::as_array)?;
    for step in steps {
        let Some(run) = step.get("run").and_then(toml::Value::as_str) else {
            continue;
        };
        for line in run.lines().filter(|l| !l.trim_start().starts_with('#')) {
            for words in commands(line) {
                if let Some(hit) = pipeline_cmd_hit(&words) {
                    return Some(hit);
                }
                if let Some((_, text)) = script(root, &words) {
                    let hit = text
                        .lines()
                        .filter(|l| !l.trim_start().starts_with('#'))
                        .flat_map(commands)
                        .find_map(|w| pipeline_cmd_hit(&w));
                    if hit.is_some() {
                        return hit;
                    }
                }
            }
        }
    }
    None
}

fn check_pipelines(cx: &Cx, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(cx.root.join(".drover/pipelines")) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let allow = &cx.config.core.pr_speed.allow;
    for path in files {
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if allow
            .iter()
            .any(|a| a.gate == name && a.rule == SpeedRule::PipelineTests)
        {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(table) = raw.parse::<toml::Table>() else {
            continue;
        };
        if pipeline_triggers(&table)
            && let Some(hit) = pipeline_test_hit(cx.root, &table)
        {
            out.push(format!(
                ".drover/pipelines/{name}.toml: pipeline runs `{hit}` on head/merge: move code checks/tests into .gatekeeper/gates/ (when = \"pr\" or when = \"nightly\"); .drover/pipelines/ is for release, promotion, deploy, and ops only"
            ));
        }
    }
}

fn check_gate(
    cx: &Cx,
    gate: &Gate,
    out: &mut Vec<String>,
    npm: &mut Vec<String>,
    browsers: &mut Vec<String>,
) {
    let allow = &cx.config.core.pr_speed.allow;
    let name = gate.id.name();
    let file = format!(".gatekeeper/gates/{name}.toml");
    let exempt = |r: SpeedRule| allow.iter().any(|a| a.gate == name && a.rule == r);
    let lines = run_lines(gate);
    let budget = cx
        .config
        .budgets
        .get(&gate.id)
        .copied()
        .unwrap_or(gate.budget)
        .0;
    for rule in hits(cx.root, gate, &lines, budget)
        .into_iter()
        .filter(|r| !exempt(*r))
    {
        if rule == SpeedRule::NpmCi {
            npm.push(file.clone());
        } else if let Some(msg) = finding(rule, budget) {
            out.push(format!("{file}: {msg}"));
        }
    }
    if is_browser(&lines) && !exempt(SpeedRule::BrowserScope) {
        if broad_browser_paths(gate) {
            out.push(format!(
                "{file}: browser gate on the PR head has overly broad paths: scope paths to UI/server/web/assets files, or move it to when = \"nightly\""
            ));
        }
        browsers.push(file);
    }
}

/// The repo's PR-head gates (`.gatekeeper/gates/*.toml` not `when = "nightly"`) run no cargo release build, no second toolchain, no test runner on a docs change, bare `npm ci` in one gate at most, no coverage, no budget over 600s, and at most one scoped browser smoke gate; `.drover/pipelines/*.toml` triggered on `head` or `merge` run no tests, lints, coverage, benchmarks, or gatekeeper; `[core.pr_speed] allow` exempts a gate or pipeline from a rule with a reason.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let allow = &cx.config.core.pr_speed.allow;
    let mut out: Vec<String> = allow
        .iter()
        .filter(|a| a.why.trim().is_empty())
        .map(|a| {
            format!(
                ".gatekeeper/config.toml: [core.pr_speed] allow {} {} has no why: write the reason the gate keeps it",
                a.gate,
                a.rule.name()
            )
        })
        .collect();
    let (mut npm, mut browsers) = (Vec::new(), Vec::new());
    for gate in local_gates(cx.root)? {
        if gate.when != When::Nightly {
            check_gate(cx, &gate, &mut out, &mut npm, &mut browsers);
        }
    }
    if npm.len() > 1 {
        out.push(format!(
            "{}: bare npm ci in {} PR-head gates: install once in one cached step keyed on the lockfile hash, or run npm ci in one gate only",
            npm.join(", "),
            npm.len()
        ));
    }
    if browsers.len() > 1 {
        out.push(format!(
            "{}: {} browser gates on the PR head (at most 1 smoke gate): move the rest to when = \"nightly\"",
            browsers.join(", "),
            browsers.len()
        ));
    }
    check_pipelines(cx, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests;
