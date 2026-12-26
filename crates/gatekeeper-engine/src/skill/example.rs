use super::rerun;
use crate::{packs, selftest};
use gatekeeper_model::Gate;

const SHOWN_LINES: usize = 20;

fn case_change(prefix: &str) -> String {
    let files = packs::under(prefix).map(|(rel, bytes)| {
        let text = std::str::from_utf8(bytes).ok();
        let fenced = |head: &str, lang: &str| {
            let text = text.unwrap_or_default().trim_end();
            format!("{head}:\n\n```{lang}\n{text}\n```\n\n")
        };
        match rel {
            "message" => fenced("Commits with the message", ""),
            "body" => fenced(
                "With the PR body (`{head}` is the case's commit, `{base}` its parent)",
                "",
            ),
            "branch" => format!("On the branch `{}`.\n\n", text.unwrap_or_default().trim()),
            "env" => fenced("With the environment", ""),
            "expect" | "passes" => String::new(),
            "release" => "The integration branch is at the case's commit: a release PR moves main up to it.\n\n".to_owned(),
            "checks.json" => fenced("The check writes `checks.json`", "json"),
            "remove" => {
                let gone = text.unwrap_or_default().lines().filter(|l| !l.is_empty());
                gone.flat_map(|gone| ["Removes `", gone, "`.\n\n"]).collect()
            }
            _ => {
                let wrote = match rel.split_once('/') {
                    Some(("_base", path)) => format!("On the base, writes `{path}`"),
                    Some(("_theirs", path)) => {
                        format!("After the branch left it, the base writes `{path}`")
                    }
                    _ => format!("Writes `{rel}`"),
                };
                if text.is_some_and(|t| t.lines().count() <= SHOWN_LINES) {
                    fenced(&wrote, "")
                } else {
                    format!("{wrote} (not shown).\n\n")
                }
            }
        }
    });
    files.collect()
}

pub(super) fn example_md(gate: &Gate) -> String {
    let head = format!(
        "# {}: what a failure looks like\n\n\
         Each case is one change on the pack's fixture repo. `gatekeeper selftest` runs every case and fails \
         unless the gate fails on it printing the line shown, so these examples cannot go stale.\n",
        gate.id
    );
    let cases = selftest::cases(gate).into_iter().map(|case| {
        let prefix = format!("{}/fixtures/{}/{case}/", gate.id.pack, gate.id.name());
        let (change, want) = (case_change(&prefix), selftest::expect(gate, case));
        let what = match (selftest::passes(gate, case), want.is_empty()) {
            (true, true) => "The gate passes.\n".to_owned(),
            (true, false) => format!("The gate passes and its log prints `{want}`.\n"),
            (false, _) => format!(
                "The gate fails and its log prints `{want}`.\n\nFix: {}. Rerun: `{}`\n",
                gate.fix,
                rerun(gate)
            ),
        };
        format!("\n## {case}\n\n{change}{what}")
    });
    head + &cases.collect::<String>()
}
