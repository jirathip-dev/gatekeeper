use super::{RunCtx, out_dir};
use crate::health::{place::JUNIT, rerun::quoted};
use crate::{Result, fetch, packs, runner};
use gatekeeper_model::{Gate, PackId};
use std::path::{Path, PathBuf};

pub(crate) type Vars = Vec<(&'static str, String)>;

pub(super) fn expand(args: &[String], cx: &RunCtx) -> Vec<String> {
    let pair = |flag: &str, value: Option<String>| {
        let value = value.into_iter();
        value.flat_map(|v| [flag.to_owned(), v]).collect()
    };
    let each = args.iter().map(|arg| match arg.as_str() {
        "{--base}" => pair("--base", cx.base.clone()),
        "{--pr-body}" => pair("--pr-body", cx.body()),
        _ => vec![arg.clone()],
    });
    each.collect::<Vec<Vec<String>>>().concat()
}

fn pack_dir(pack: PackId, dir: &str, out: &Path) -> Result<PathBuf> {
    let to = out.join("pack").join(pack.to_string()).join(dir);
    packs::materialize(&format!("{pack}/{dir}/"), &to)?;
    Ok(to)
}

/// # Errors
pub fn script(root: &Path, pack: PackId, script: &str, args: &[String]) -> Result<i32> {
    let path = pack_dir(pack, "scripts", &out_dir(root))?.join(script);
    let mut all = vec![path.to_string_lossy().into_owned()];
    all.extend_from_slice(args);
    runner::attached("node", &all, root)
}

pub(crate) fn filled(run: &str, gate: &Gate, vars: &Vars, cx: &RunCtx) -> Result<String> {
    let mut line = run.to_owned();
    let base = cx.base.as_ref().map(|b| format!("--base {b}"));
    let proptest = cx.config.rust.proptest.clone().unwrap_or_default();
    let own = [
        ("{--base}", base.unwrap_or_default()),
        ("{pr-body}", cx.body().unwrap_or_default()),
        ("{proptest-cases}", proptest.cases.to_string()),
        (
            "{proptest-nightly-cases}",
            proptest.nightly_cases.to_string(),
        ),
    ];
    for (var, value) in vars.iter().chain(&own) {
        line = match *var {
            JUNIT => line.replace(var, &quoted(value)),
            var => line.replace(var, value),
        };
    }
    for dir in ["files", "scripts"] {
        let to = pack_dir(gate.id.pack, dir, &cx.out)?;
        line = line.replace(&format!("{{{dir}}}"), &to.to_string_lossy());
    }
    for tool in fetch::named_in(run) {
        let bin = cx.tool(tool)?;
        line = line.replace(&format!("{{tool:{tool}}}"), &bin.to_string_lossy());
    }
    Ok(line)
}

#[cfg(test)]
mod tests;
