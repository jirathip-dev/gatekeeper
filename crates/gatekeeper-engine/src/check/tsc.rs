use crate::run::CheckCx as Cx;
use crate::{Error, Result, runner};
use serde_json::Value;
use std::path::{Path, PathBuf};

const STRICT_FLAGS: &[&str] = &[
    "alwaysStrict",
    "noImplicitAny",
    "noImplicitThis",
    "strictBindCallApply",
    "strictBuiltinIteratorReturn",
    "strictFunctionTypes",
    "strictNullChecks",
    "strictPropertyInitialization",
    "useUnknownInCatchVariables",
];

fn tsc(root: &Path, project: &str) -> Option<PathBuf> {
    root.join(project)
        .ancestors()
        .take_while(|d| d.starts_with(root))
        .map(|d| d.join("node_modules/.bin/tsc"))
        .find(|p| p.is_file())
}

fn floor(project: &str, shown: &str) -> Vec<String> {
    let shown: Value = serde_json::from_str(shown).unwrap_or_default();
    let option = |f: &str| shown.pointer(&format!("/compilerOptions/{f}"))?.as_bool();
    let at = format!("{project}/tsconfig.json");
    let loose = option("strict") != Some(true);
    let loose = loose.then(|| format!("{at}: does not set \"strict\": true"));
    let off = STRICT_FLAGS.iter().filter(|f| option(f) == Some(false));
    let off = off.map(|f| format!("{at}: switches {f} off; strict needs every strict flag on"));
    loose.into_iter().chain(off).collect()
}

/// After `[ts] install`, each project's tsconfig holds the strict floor and `tsc --noEmit -p` passes.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let ts = cx.ts_installed()?;
    let mut findings = Vec::new();
    for project in &ts.projects {
        let tsc = tsc(cx.root, project).ok_or_else(|| {
            Error(format!(
                "{project}: no node_modules/.bin/tsc in it or above it: [ts] install must install typescript"
            ))
        })?;
        let tsc = tsc.to_string_lossy();
        let shown = runner::capture(&tsc, &["--showConfig", "-p", project], cx.root)?;
        findings.extend(floor(project, &runner::stdout(&shown)));
        let args = ["--noEmit", "--pretty", "false", "-p", project];
        let out = runner::capture(&tsc, &args, cx.root)?;
        if !out.status.success() {
            let text = runner::stdout(&out);
            if text.is_empty() {
                findings.push(format!("{project}: tsc exited {}", out.status));
            }
            findings.extend(text.lines().map(str::to_owned));
        }
    }
    Ok(findings)
}
