use super::machete::workspace;
use crate::graph::cargo;
use crate::ratchet::reports;
use crate::run::CheckCx as Cx;
use crate::{Result, fs, packs, runner};

/// One more clippy pass with `too_many_lines` and `cognitive_complexity` forced on through every `allow`; each function over a threshold is a finding.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let (dir, prefix) = workspace(cx);
    packs::materialize("rust/files/", cx.scratch)?;
    let conf = format!("CLIPPY_CONF_DIR={}", cx.scratch.to_string_lossy());
    let packages = cargo::package_args(cx.root, cx.projects)?;
    let mut args = vec![conf.as_str(), "cargo", "clippy"];
    args.extend(packages.iter().map(String::as_str));
    args.extend([
        "--all-targets",
        "--all-features",
        "--locked",
        "--message-format=json",
        "--",
        "--cap-lints",
        "warn",
        "-A",
        "warnings",
        "--force-warn",
        "clippy::too_many_lines",
        "--force-warn",
        "clippy::cognitive_complexity",
    ]);
    let out = cx.programs.capture("env", &args, (&dir, &[]))?;
    if !out.status.success() {
        return Err(runner::failed("cargo clippy", &out));
    }
    let found = reports::clippy(&runner::stdout(&out));
    Ok(found.into_iter().map(|f| fs::join(&prefix, &f)).collect())
}
