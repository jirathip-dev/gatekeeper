use super::test_runner::{commands, run_lines};
use crate::Result;
use crate::packs::local_gates;
use crate::run::CheckCx as Cx;
use gatekeeper_model::{Gate, SpeedRule, When};

const TEST_RUNNERS: [&str; 4] = ["cargo", "nextest", "vitest", "playwright"];

fn release(words: &[&str]) -> bool {
    let cargo = words.iter().any(|w| w.contains("cargo"));
    let builds = words
        .iter()
        .any(|w| ["build", "test", "nextest", "run"].contains(w));
    let profile = words.contains(&"--release")
        || words.contains(&"--profile=release")
        || words.windows(2).any(|w| w == ["--profile", "release"]);
    cargo && builds && profile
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

fn hits(gate: &Gate) -> Vec<SpeedRule> {
    let lines = run_lines(gate);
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
    found
}

/// The repo's PR-head gates (`.gatekeeper/gates/*.toml` not `when = "nightly"`) run no cargo release build, no second toolchain, no test runner on a docs change, and bare `npm ci` in one gate at most; `[core.pr_speed] allow` exempts a gate from a rule with a reason.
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
    let mut npm = Vec::new();
    for gate in local_gates(cx.root)? {
        if gate.when == When::Nightly {
            continue;
        }
        let name = gate.id.name();
        let file = format!(".gatekeeper/gates/{name}.toml");
        let exempt = |r: SpeedRule| allow.iter().any(|a| a.gate == name && a.rule == r);
        for rule in hits(&gate).into_iter().filter(|r| !exempt(*r)) {
            let found = match rule {
                SpeedRule::Release => {
                    "a cargo release build on the PR head: move perf, soak and release builds to when = \"nightly\""
                }
                SpeedRule::Toolchain => {
                    "a second toolchain (RUSTUP_TOOLCHAIN= or cargo +<toolchain>) on the PR head: move secondary toolchains (stable, msrv) to when = \"nightly\" or post-merge"
                }
                SpeedRule::DocsPaths => {
                    "a docs/ glob in paths of a gate that runs tests: a docs change reruns them: drop the docs glob from paths"
                }
                SpeedRule::NpmCi => {
                    npm.push(file.clone());
                    continue;
                }
            };
            out.push(format!("{file}: {found}"));
        }
    }
    if npm.len() > 1 {
        out.push(format!(
            "{}: bare npm ci in {} PR-head gates: install once in one cached step keyed on the lockfile hash, or run npm ci in one gate only",
            npm.join(", "),
            npm.len()
        ));
    }
    Ok(out)
}
