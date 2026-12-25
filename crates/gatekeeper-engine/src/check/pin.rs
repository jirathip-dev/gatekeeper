use crate::pin::{call, is_commit, workflow_files};
use crate::run::CheckCx as Cx;
use crate::{BUILD, Result, VERSION, config, fs, packs};

const WRAPPER: &str = ".gatekeeper/run";

fn line(at: &str, line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let code = line.split('#').next().unwrap_or_default();
    if code.contains("secrets: inherit") {
        out.push(format!("{at}: secrets: inherit; pass each secret by name"));
    }
    let Some((_, git_ref, comment)) = call(line) else {
        return out;
    };
    if !is_commit(git_ref) {
        out.push(format!("{at}: @{git_ref} is not a 40-hex commit"));
    } else if BUILD != Some(git_ref) {
        let build = BUILD.unwrap_or("known");
        out.push(format!(
            "{at}: @{git_ref} is not {build}, the commit this gatekeeper was built from"
        ));
    }
    if comment != format!("v{VERSION}") {
        out.push(format!(
            "{at}: the comment is {comment}, the pin is v{VERSION}"
        ));
    }
    out
}

/// Every gatekeeper workflow call names this build's commit and version and no `secrets: inherit`; the wrapper is this version's.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    config::load(cx.root)?;
    let mut out = Vec::new();
    for path in workflow_files(cx.root) {
        let file = path.strip_prefix(cx.root).unwrap_or(&path).display();
        let text = fs::read(&path)?;
        let lines = text.lines().zip(1..);
        out.extend(lines.flat_map(|(l, n)| line(&format!("{file}:{n}"), l)));
    }
    let wrapper = fs::text(&cx.root.join(WRAPPER));
    if packs::text("core/files/run") != Some(&wrapper) {
        out.push(format!(
            "{WRAPPER} differs from the wrapper of gatekeeper {VERSION}; run ./.gatekeeper/run pin {VERSION}"
        ));
    }
    Ok(out)
}
