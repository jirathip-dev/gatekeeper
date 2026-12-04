use crate::support::{CONFIG, gk, repo};

const OVER_GATE: &str = "about = \"passes slowly\"\nfix = \"fix the type error\"\nbudget_secs = 1\nrun = \"sleep 1.2\"\n";

fn hosted(event: &'static str) -> [(&'static str, &'static str); 5] {
    [
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
        ("GATEKEEPER_CACHE_HIT", "true"),
        ("GITHUB_EVENT_NAME", event),
        ("GITHUB_REF", "refs/pull/7/merge"),
    ]
}

#[test]
fn an_over_budget_pass_on_a_pull_request_names_its_budget_not_the_fix() {
    let root = repo("check-over-pr", CONFIG, &[("slow", OVER_GATE)]);
    let (code, out) = gk(&root, &["check"], &hosted("pull_request"));
    assert_eq!(code, 1, "{out}");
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
fn an_over_budget_pass_on_a_push_or_schedule_is_slow_and_passes() {
    let nightly = format!("{OVER_GATE}when = \"nightly\"\n");
    for (event, gate) in [("push", OVER_GATE), ("schedule", nightly.as_str())] {
        let root = repo(&format!("check-over-{event}"), CONFIG, &[("slow", gate)]);
        let (code, out) = gk(&root, &["check"], &hosted(event));
        assert_eq!(code, 0, "{event}: {out}");
        assert!(out.contains("slow  local/slow"), "{event}: {out}");
    }
}
