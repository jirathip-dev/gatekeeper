use crate::cli::{self, Args, say};
use gatekeeper_engine::{Error, cache, ci, config, plan};
use gatekeeper_model::{Config, Event, Pin, Plan};
use serde_json::{Map, Value};
use std::path::Path;
use std::process::ExitCode;

const RUNNERS: &str = r#"{"linux": "ubuntu-latest", "macos": "macos-latest"}"#;

fn planned(args: &Args) -> Result<(Plan, Map<String, Value>, Config), Error> {
    let root = cli::root()?;
    let config = config::load(&root)?;
    let runners: Map<String, Value> =
        serde_json::from_str(args.value("--runners").unwrap_or(RUNNERS))
            .map_err(|e| Error(format!("--runners: {e}")))?;
    let hosts = |p| ci::host(&runners, p);
    let mut plan = plan::repo(&config, &root, &hosts, &args.filter()?)?;
    if args.has("--light") && matches!(cli::event(), Event::PullRequest { .. }) {
        plan.jobs.retain(|j| !config.legs.contains_key(&j.leg));
    }
    Ok((plan, runners, config))
}

fn plan_matrix(args: &Args) -> Result<String, Error> {
    let (plan, runners, config) = planned(args)?;
    let full = args.has("--all");
    let event = cli::event();
    let mode = cache::mode(
        config.cache.as_ref(),
        &event,
        full,
        false,
        &config.integration,
    );
    let checkout = matches!(config.pin, Pin::Checkout(_));
    let save = matches!(&event, Event::Push { branch } if *branch == config.integration);
    let timings = args.value("--timings").unwrap_or_default();
    let matrix = ci::matrix(&plan, &runners, checkout, (&mode, timings, save))?;
    Ok(format!("{matrix}\nbody-edit={}", cli::body_edit()))
}

fn done(args: &Args) -> Result<bool, Error> {
    let (plan, _, _) = planned(args)?;
    let reports = args
        .value("--reports")
        .ok_or_else(|| Error("ci done needs --reports DIR".into()))?;
    let out = args.value("--timings-out").map(Path::new);
    let entry = args.value("--entry").map(Path::new);
    let (table, mut problems) = ci::done(&plan, Path::new(reports), (entry, out))?;
    let verdict = args.value("--verdict").map(Path::new);
    if cli::body_edit() {
        match verdict.map(std::fs::read_to_string) {
            Some(Ok(full)) => problems.extend(ci::kept(&plan, &full)),
            _ => problems.push(
                "a body edit found no full run's verdict at its head: rerun that run or push"
                    .into(),
            ),
        }
    } else if let Some(path) = verdict {
        let lines = problems
            .iter()
            .map(|p| p.clone() + "\n")
            .collect::<String>();
        std::fs::write(path, lines).map_err(|e| Error::at(path, e))?;
    }
    say(&table);
    for p in &problems {
        say(&format!("FAIL {p}"));
    }
    Ok(!problems.is_empty())
}

/// `ci plan [--pack P] [--runners JSON] [--timings ENTRY] [--all] [--light]` prints the job matrices; `ci done --reports DIR [--runners JSON] [--entry DIR] [--timings-out DIR] [--verdict FILE] [--light]` merges the reports and compares each leg's time with the entry's; a full run writes its problems to the verdict, a body edit adds the verdict's lines of the gates it did not run again.
pub fn run(args: &[String]) -> ExitCode {
    let Some((sub, rest)) = args.split_first() else {
        return cli::usage_error(&"ci: plan or done");
    };
    let parsed = Args::parse(
        rest,
        &[
            "--pack",
            "--runners",
            "--reports",
            "--timings",
            "--timings-out",
            "--entry",
            "--verdict",
        ],
        &["--all", "--light"],
    );
    match sub.as_str() {
        "plan" => match parsed.and_then(|a| plan_matrix(&a)) {
            Ok(line) => {
                say(&line);
                ExitCode::SUCCESS
            }
            Err(e) => cli::usage_error(&e),
        },
        "done" => match parsed.and_then(|a| done(&a)) {
            Ok(failed) => cli::exit(failed),
            Err(e) => cli::usage_error(&e),
        },
        other => cli::usage_error(&format!("ci {other}: plan or done")),
    }
}
