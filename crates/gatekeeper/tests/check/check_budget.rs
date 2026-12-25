use crate::support::{CONFIG, gk, repo};
use std::fs;

const OVER_GATE: &str = "about = \"passes slowly\"\nfix = \"fix the type error\"\nbudget_secs = 1\nrun = \"sleep 1.2\"\n";

#[test]
fn bug_188_an_over_budget_pass_in_a_warm_ci_run_names_its_budget_not_the_fix() {
    let root = repo("check-over-warm", CONFIG, &[("slow", OVER_GATE)]);
    fs::create_dir_all(root.join("target/gatekeeper")).expect("an earlier run's output");
    let (code, out) = gk(&root, &["check", "--ci"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(" · host ci · "), "{out}");
    assert!(out.contains("OVER  local/slow"), "{out}");
    assert!(
        out.contains(
            "over: it passed but ran past its 1s budget: raise `\"local/slow\" = <secs>` under [budgets] in .gatekeeper/config.toml"
        ),
        "{out}"
    );
    assert!(!out.contains("fix the type error"), "{out}");
}

#[test]
fn an_over_budget_pass_in_a_cold_ci_run_or_on_a_lane_is_slow_and_passes() {
    for (name, args) in [("cold", &["check", "--ci"][..]), ("lane", &["check"])] {
        let root = repo(
            &format!("check-over-{name}"),
            CONFIG,
            &[("slow", OVER_GATE)],
        );
        let (code, out) = gk(&root, args, &[("GITHUB_ACTIONS", "true")]);
        assert_eq!(code, 0, "{name}: {out}");
        assert!(out.contains("slow  local/slow"), "{name}: {out}");
    }
}
