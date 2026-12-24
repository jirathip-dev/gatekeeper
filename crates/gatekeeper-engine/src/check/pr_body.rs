use crate::run::CheckCx as Cx;
use crate::{Error, Result, fs, runner};

fn merge_of(subject: &str, integration: &str) -> bool {
    let cut = |s: &str, prefix: &str| s.strip_prefix(prefix).unwrap_or(s).to_owned();
    let Some(mut s) = subject.strip_prefix("Merge ").map(str::to_owned) else {
        return false;
    };
    for prefix in ["remote-tracking ", "branch ", "'", "origin/"] {
        s = cut(&s, prefix);
    }
    let rest = s.strip_prefix(integration).map(|t| cut(t, "'"));
    rest.is_some_and(|t| t.is_empty() || t.starts_with(' '))
}

fn names(low: &str, sha: &str) -> bool {
    let c = sha.get(..7).unwrap_or(sha).to_ascii_lowercase();
    (low.match_indices(&c)).any(|(i, _)| !low[..i].ends_with(|ch: char| ch.is_ascii_hexdigit()))
}

fn named_head(cx: &Cx, body: &str, head: &str) -> Option<String> {
    let git = |a: &[&str]| Some(runner::git(cx.root, a).ok()?.trim().to_owned());
    let low = body.to_ascii_lowercase();
    let mut c = head.to_owned();
    while !names(&low, &c) {
        let subject = git(&["log", "-1", "--format=%s", &c]);
        let parent = subject
            .filter(|s| merge_of(s, &cx.config.integration))
            .and_then(|_| git(&["rev-parse", &format!("{c}^1")]));
        let Some(p) = parent else {
            return Some(format!(
                "the PR body's evidence names no sha of head {head:.7}: re-run the gates at the head and `gh pr edit --body` with it"
            ));
        };
        c = p;
    }
    None
}

fn fault(cx: &Cx, body: &str, head: &str) -> Option<String> {
    let lines = || body.lines().map(str::trim);
    if !lines().any(|l| l.eq_ignore_ascii_case("## For humans")) {
        return Some(
            "the PR body has no `## For humans` section: add 2-4 plain lines, `gh pr edit --body`"
                .into(),
        );
    }
    let generated = |l: &&str| {
        l.trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
            .starts_with("Generated with")
    };
    if let Some(l) = lines().find(generated) {
        return Some(format!(
            "the PR body carries `{l}`: drop it, `gh pr edit --body`"
        ));
    }
    named_head(cx, body, head)
}

/// The PR body names the head or a commit under its integration merges, has `## For humans`, has no "Generated with" line.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(file) = cx.pr_body else {
        cx.say("no PR body: nothing to check");
        return Ok(Vec::new());
    };
    let body = fs::read(file)?;
    let head = match cx.facts.head.as_deref().filter(|h| !h.is_empty()) {
        Some(h) => h.to_owned(),
        None => runner::git(cx.root, &["rev-parse", "HEAD"])?
            .trim()
            .to_owned(),
    };
    if head.len() < 7 || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error(format!(
            "the head {head:?} is no commit sha: give at least 7 hex digits"
        )));
    }
    let fault = fault(cx, &body, &head);
    Ok(fault.map(|f| format!("PR_BODY: {f}")).into_iter().collect())
}
