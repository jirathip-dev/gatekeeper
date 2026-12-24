use super::test_runner::{code, commands, find_command, run_lines};
use crate::packs::local_gates;
use crate::run::CheckCx as Cx;
use crate::{Result, fs};
use gatekeeper_model::{Gate, SpeedRule, When};
use serde_json::Value;

const TEST_RUNNERS: [&str; 4] = ["cargo", "nextest", "vitest", "playwright"];
const BROWSER_MARKERS: [&str; 4] = ["playwright", "chrome.sh", "webkit.sh", "ui-audit"];
const HASHES: [&str; 4] = ["sha256sum", "shasum", "hashFiles", "md5sum"];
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

fn pair(words: &[&str], hit: impl Fn(&str, &str) -> bool) -> bool {
    words.windows(2).any(|w| matches!(w, [a, b] if hit(a, b)))
}

fn release(words: &[&str]) -> bool {
    let mut rest = words.iter();
    let mut cargo_builds = false;
    while let Some(w) = rest.next() {
        cargo_builds |= w.contains("cargo") && builds(rest.as_slice());
    }
    let profile = |w: &&str| ["--release", "--profile=release"].contains(w);
    cargo_builds
        && (words.iter().any(profile) || pair(words, |a, b| (a, b) == ("--profile", "release")))
}

fn coverage(words: &[&str]) -> Option<String> {
    let covers = |w: &&&str| {
        w.contains("llvm-cov")
            || w.contains("tarpaulin")
            || **w == "--coverage"
            || w.starts_with("--coverage=")
    };
    words.iter().find(covers).map(ToString::to_string)
}

fn broad_browser_paths(gate: &Gate) -> bool {
    let broad = |glob: String| {
        let g = glob.trim_start_matches("./");
        matches!(g, "**" | "*" | "crates/**" | "crates/*") || g.starts_with("**/")
    };
    (gate.paths.is_empty() && gate.projects.is_empty())
        || gate.paths.iter().any(|g| broad(g.to_string()))
}

fn findings(cx: &Cx, gate: &Gate, lines: &[String], budget: u32) -> Vec<(SpeedRule, String)> {
    let any = |hit: &dyn Fn(&str, &[&str]) -> bool| {
        let mut lines = lines.iter();
        lines.any(|l| commands(l).any(|w| hit(l, &w)))
    };
    let tests = any(&|_, w| w.iter().any(|w| TEST_RUNNERS.iter().any(|t| w.contains(t))));
    let mut globs = gate.paths.iter().map(ToString::to_string);
    let docs = globs.any(|g| g.starts_with("docs/") || g.contains("/docs/"));
    let toolchain = any(&|l, w| {
        l.contains("RUSTUP_TOOLCHAIN=") || pair(w, |c, t| c.contains("cargo") && t.starts_with('+'))
    });
    let covered = gate.coverage.is_some()
        || find_command(cx.root, lines.iter().map(String::as_str), coverage).is_some();
    let rules = [
        (
            SpeedRule::Release,
            any(&|_, w| release(w)),
            "a cargo release build on the PR head: move perf, soak and release builds to when = \"nightly\"".into(),
        ),
        (
            SpeedRule::Toolchain,
            toolchain,
            "a second toolchain (RUSTUP_TOOLCHAIN= or cargo +<toolchain>) on the PR head: move secondary toolchains (stable, msrv) to when = \"nightly\" or post-merge".into(),
        ),
        (
            SpeedRule::DocsPaths,
            tests && docs,
            "a docs/ glob in paths of a gate that runs tests: a docs change reruns them: drop the docs glob from paths".into(),
        ),
        (
            SpeedRule::Coverage,
            covered,
            "coverage on the PR head (llvm-cov, tarpaulin, --coverage or [coverage]): move coverage gates to when = \"nightly\"".into(),
        ),
        (
            SpeedRule::MaxBudget,
            budget > MAX_PR_BUDGET_SECS,
            format!("budget_secs is {budget}s, over the {MAX_PR_BUDGET_SECS}s PR-head cap: trim or shard the gate, or move it to when = \"nightly\""),
        ),
    ];
    let hit = rules.into_iter().filter(|(_, hit, _)| *hit);
    hit.map(|(rule, _, text)| (rule, text)).collect()
}

fn is_gatekeeper_cmd(words: &[&str]) -> bool {
    let mut rest = words.iter().skip_while(|w| w.contains('='));
    let first = rest.next().copied().unwrap_or_default();
    let cmd = match first {
        "bash" | "sh" | "zsh" | "exec" => rest.next().copied().unwrap_or_default(),
        w => w,
    };
    let cmd = cmd.trim_matches(['"', '\'']);
    cmd == "gatekeeper" || cmd.ends_with("/gatekeeper") || cmd.ends_with(".gatekeeper/run")
}

fn base(word: &str) -> &str {
    let word = word.trim_matches(['"', '\'']);
    word.rsplit('/').next().unwrap_or(word)
}

fn pipeline_cmd_hit(words: &[&str]) -> Option<String> {
    let mut pairs = words.windows(2).filter_map(|w| match w {
        [a, b] => Some((base(a), *b)),
        _ => None,
    });
    let known = pairs.find(|p| {
        matches!(
            p,
            ("cargo", "test" | "nextest" | "clippy" | "bench") | ("npm" | "pnpm" | "swift", "test")
        )
    });
    if let Some((tool, verb)) = known {
        return Some(format!("{tool} {verb}"));
    }
    if is_gatekeeper_cmd(words) {
        return Some("gatekeeper".into());
    }
    let npm = ["pnpm", "npm"].into_iter().find(|t| words.contains(t));
    let test = |w: &&str| *w == "test" || w.starts_with("test:");
    if let Some(npm) = npm.filter(|_| words.iter().any(test)) {
        return Some(format!("{npm} test"));
    }
    let tool = words.iter().find_map(|w| {
        let runners = ["vitest", "playwright", "llvm-cov", "tarpaulin"];
        let bench = |b: &str| b == "bench" || b.starts_with("bench-") || b.starts_with("bench.");
        let runner = runners.into_iter().find(|t| w.contains(t));
        runner.or_else(|| bench(base(w)).then_some("bench"))
    });
    tool.map(str::to_owned)
}

fn pipeline(cx: &Cx, table: &Value) -> Option<String> {
    let head = |s: &str| matches!(s, "head" | "merge");
    let on = table.get("on");
    let triggers = on.and_then(Value::as_str).is_some_and(head) || fs::strings(on).any(head);
    let steps = table.get("step").and_then(Value::as_array)?.iter();
    let runs = steps.filter_map(|s| s.get("run")?.as_str());
    let hit = find_command(cx.root, runs.flat_map(code), pipeline_cmd_hit);
    hit.filter(|_| triggers)
}

fn exempt(cx: &Cx, name: &str, rule: SpeedRule) -> bool {
    let mut allow = cx.config.core.pr_speed.allow.iter();
    allow.any(|a| a.gate == name && a.rule == rule)
}

fn pipelines(cx: &Cx) -> impl Iterator<Item = String> {
    let files = fs::named(&cx.root.join(".drover/pipelines"), "toml").into_iter();
    files.filter_map(|path| {
        let name = path.file_stem()?.to_str()?;
        if exempt(cx, name, SpeedRule::PipelineTests) {
            return None;
        }
        let hit = pipeline(cx, &fs::toml(&path).ok()?)?;
        Some(format!(
            ".drover/pipelines/{name}.toml: pipeline runs `{hit}` on head/merge: move code checks/tests into .gatekeeper/gates/ (when = \"pr\" or when = \"nightly\"); .drover/pipelines/ is for release, promotion, deploy, and ops only"
        ))
    })
}

/// The repo's PR-head gates (`.gatekeeper/gates/*.toml` not `when = "nightly"`) run no cargo release build, no second toolchain, no test runner on a docs change, bare `npm ci` in one gate at most, no coverage, no budget over 600s, and at most one scoped browser smoke gate; `.drover/pipelines/*.toml` triggered on `head` or `merge` run no tests, lints, coverage, benchmarks, or gatekeeper; `[core.pr_speed] allow` exempts a gate or pipeline from a rule with a reason.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let allow = cx.config.core.pr_speed.allow.iter();
    let bare = allow.filter(|a| a.why.trim().is_empty()).map(|a| {
        format!(
            ".gatekeeper/config.toml: [core.pr_speed] allow {} {} has no why: write the reason the gate keeps it",
            a.gate,
            a.rule.name()
        )
    });
    let mut out: Vec<String> = bare.collect();
    let (mut npm, mut browsers) = (Vec::new(), Vec::new());
    for gate in local_gates(cx.root)? {
        if gate.when == When::Nightly {
            continue;
        }
        let name = gate.id.name();
        let file = format!(".gatekeeper/gates/{name}.toml");
        let lines = run_lines(&gate);
        let budget = cx.config.budgets.get(&gate.id).unwrap_or(&gate.budget).0;
        let found = findings(cx, &gate, &lines, budget).into_iter();
        let found = found.filter(|(rule, _)| !exempt(cx, name, *rule));
        out.extend(found.map(|(_, text)| format!("{file}: {text}")));
        let bare = |l: &String| {
            let ci = commands(l).any(|w| pair(&w, |a, b| (a, b) == ("npm", "ci")));
            ci && !HASHES.iter().any(|h| l.contains(h))
        };
        if lines.iter().any(bare) && !exempt(cx, name, SpeedRule::NpmCi) {
            npm.push(file.clone());
        }
        let mut words = lines.iter().flat_map(|l| commands(l)).flatten();
        let browser = words.any(|w| BROWSER_MARKERS.iter().any(|m| w.contains(m)));
        if browser && !exempt(cx, name, SpeedRule::BrowserScope) {
            if broad_browser_paths(&gate) {
                out.push(format!(
                    "{file}: browser gate on the PR head has overly broad paths: scope paths to UI/server/web/assets files, or move it to when = \"nightly\""
                ));
            }
            browsers.push(file);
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
    out.extend(pipelines(cx));
    Ok(out)
}

#[cfg(test)]
mod tests;
