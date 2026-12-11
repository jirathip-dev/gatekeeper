use crate::support::{CONFIG, OK, gk, repo};
use std::fs;

#[test]
fn pr_speed_refuses_an_unknown_rule_in_its_allow_list() {
    let config = format!(
        "{CONFIG}\n[core.pr_speed]\nallow = [{{ gate = \"ok\", rule = \"slow\", why = \"x\" }}]\n"
    );
    let root = repo("pr-speed-rule", &config, &[("ok", OK)]);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("unknown variant `slow`"), "{out}");
}

const CORE: &str = "packs = [\"core\"]\nintegration = \"main\"\npin = \"checkout\"\n";

#[test]
fn pr_speed_catches_tarpaulin_coverage_flag_and_script_llvm_cov() {
    let tarpaulin =
        "about = \"cov\"\nfix = \"none\"\nbudget_secs = 60\nrun = \"cargo tarpaulin\"\n";
    let vitest =
        "about = \"cov\"\nfix = \"none\"\nbudget_secs = 60\nrun = \"npx vitest run --coverage\"\n";
    let scripted =
        "about = \"cov\"\nfix = \"none\"\nbudget_secs = 60\nrun = \"bash scripts/cov.sh\"\n";
    let root = repo(
        "pr-speed-cov",
        CORE,
        &[
            ("tarp", tarpaulin),
            ("vitest", vitest),
            ("scripted", scripted),
        ],
    );
    fs::create_dir_all(root.join("scripts")).expect("scripts dir");
    fs::write(
        root.join("scripts/cov.sh"),
        "#!/bin/sh\n# llvm-cov comment\nxcrun llvm-cov report\n",
    )
    .expect("script");
    let (code, out) = gk(&root, &["check", "--gate", "core/pr-speed"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(".gatekeeper/gates/tarp.toml: coverage on the PR head"),
        "{out}"
    );
    assert!(
        out.contains(".gatekeeper/gates/vitest.toml: coverage on the PR head"),
        "{out}"
    );
    assert!(
        out.contains(".gatekeeper/gates/scripted.toml: coverage on the PR head"),
        "{out}"
    );
}

#[test]
fn pr_speed_allows_nightly_coverage_table_and_catches_budget_override() {
    let cov = concat!(
        "about = \"cov\"\nfix = \"none\"\nbudget_secs = 900\nwhen = \"nightly\"\n",
        "needs = [\"coverage\"]\nrun = \"cargo llvm-cov --workspace\"\n\n",
        "[coverage]\ntool = \"llvm-cov\"\nsummary = \"target/cov.json\"\n",
    );
    let config = format!("{CORE}\n[budgets]\n\"local/ok\" = 900\n");
    let root = repo("pr-speed-budget", &config, &[("cov", cov), ("ok", OK)]);
    let (code, out) = gk(&root, &["check", "--gate", "core/pr-speed"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(!out.contains("cov.toml"), "{out}");
    assert!(
        out.contains(".gatekeeper/gates/ok.toml: budget_secs is 900s, over the 600s PR-head cap"),
        "{out}"
    );
}

#[test]
fn pr_speed_catches_unscoped_and_star_browser_gates() {
    let unscoped =
        "about = \"e2e\"\nfix = \"none\"\nbudget_secs = 120\nrun = \"npx playwright test\"\n";
    let star = "about = \"audit\"\nfix = \"none\"\nbudget_secs = 120\npaths = [\"**\"]\nrun = \"scripts/ui-audit.sh\"\n";
    let root = repo(
        "pr-speed-browser",
        CORE,
        &[("audit", star), ("e2e", unscoped)],
    );
    let (code, out) = gk(&root, &["check", "--gate", "core/pr-speed"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(
            ".gatekeeper/gates/audit.toml: browser gate on the PR head has overly broad paths"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            ".gatekeeper/gates/e2e.toml: browser gate on the PR head has overly broad paths"
        ),
        "{out}"
    );
    assert!(
        out.contains("2 browser gates on the PR head (at most 1 smoke gate)"),
        "{out}"
    );
}

#[test]
fn pr_speed_catches_pipeline_tests_commands_and_scripts_but_allows_release() {
    let root = repo("pr-speed-pipelines", CORE, &[("ok", OK)]);
    let pipes = root.join(".drover/pipelines");
    fs::create_dir_all(&pipes).expect("pipelines dir");
    fs::create_dir_all(root.join("scripts")).expect("scripts dir");
    fs::write(
        root.join("scripts/api-cov.sh"),
        "#!/bin/sh\ncargo llvm-cov --workspace\n",
    )
    .expect("script");
    fs::write(
        pipes.join("release.toml"),
        "on = [\"merge\"]\nbranch = [\"main\"]\n\n[[step]]\nname = \"build\"\nrun = \"cargo build --release -p gatekeeper\"\n",
    )
    .expect("release");
    fs::write(
        pipes.join("check.toml"),
        "on = [\"head\"]\n\n[[step]]\nname = \"gk\"\nrun = \"./.gatekeeper/run check\"\n",
    )
    .expect("check");
    fs::write(
        pipes.join("cov.toml"),
        "on = [\"merge\"]\n\n[[step]]\nname = \"cov\"\nrun = \"sh scripts/api-cov.sh\"\n",
    )
    .expect("cov");
    fs::write(
        pipes.join("swift.toml"),
        "on = \"head\"\n\n[[step]]\nname = \"s\"\nrun = \"swift test\"\n",
    )
    .expect("swift");
    fs::write(
        pipes.join("bench.toml"),
        "on = [\"merge\"]\n\n[[step]]\nname = \"b\"\nrun = \"cd bench && npm run build\"\n",
    )
    .expect("bench");
    let (code, out) = gk(&root, &["check", "--gate", "core/pr-speed"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(!out.contains("release.toml"), "{out}");
    assert!(
        out.contains(".drover/pipelines/bench.toml: pipeline runs `bench`"),
        "{out}"
    );
    assert!(
        out.contains(".drover/pipelines/check.toml: pipeline runs `gatekeeper`"),
        "{out}"
    );
    assert!(
        out.contains(".drover/pipelines/cov.toml: pipeline runs `llvm-cov`"),
        "{out}"
    );
    assert!(
        out.contains(".drover/pipelines/swift.toml: pipeline runs `swift test`"),
        "{out}"
    );
}
