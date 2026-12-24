use crate::repo::Files;
use crate::run::CheckCx as Cx;
use crate::{Result, fs};
use gatekeeper_model::PrivateNames;

fn hits<'a>(names: &'a PrivateNames, text: &'a str, at: &'a str) -> impl Iterator<Item = String> {
    (text.lines().zip(1..))
        .filter_map(move |(l, n)| Some(format!("private-name #{} at {at}:{n}", names.hit(l)?)))
}

/// The tracked files, the commit messages since the base (a push run: since its `before`) and the PR body against the private names; no list: `list-missing`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(names) = cx.facts.names.as_ref() else {
        return Ok(vec![
            "list-missing: no private-names list for a public repo: set $DROVER_PRIVATE_NAMES (CI: the private-names secret); a private repo turns core/hygiene off with a reason".into(),
        ]);
    };
    let mut rows = Vec::new();
    for p in cx.repo.files(Files::Tracked)? {
        rows.extend(hits(names, &fs::text(&cx.root.join(&p)), &p));
    }
    if let Some(base) = cx.base {
        for c in cx.repo.log(base)? {
            let (sha, found) = (&c.sha, c.body.lines().filter_map(|l| names.hit(l)));
            rows.extend(found.map(|n| format!("private-name #{n} at commit {sha:.7} message")));
        }
    }
    if let Some(file) = cx.pr_body {
        rows.extend(hits(names, &fs::read(&cx.root.join(file))?, "PR body"));
    }
    let names = names.count();
    let note = format!(
        "{} hit(s) of {names} private name(s); names are never printed",
        rows.len()
    );
    cx.say(note);
    Ok(rows)
}
