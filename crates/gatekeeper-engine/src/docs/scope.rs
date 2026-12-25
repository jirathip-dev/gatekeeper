use crate::arch::{any, walk};
use gatekeeper_model::{AGENT_TEXT, DOCS, DocsConfig, Glob, RECORDS};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Record,
    AgentText,
    Current,
}

pub(crate) struct Doc {
    pub path: String,
    pub class: Class,
}

fn globs<'a>(fixed: &[&str], own: impl IntoIterator<Item = &'a Glob>) -> Vec<Glob> {
    let fixed = fixed.iter().map(|g| Glob::try_from((*g).to_owned()));
    let fixed = fixed.filter_map(Result::ok);
    fixed.chain(own.into_iter().cloned()).collect()
}

pub(crate) fn docs(root: &Path, d: &DocsConfig) -> Vec<Doc> {
    let paths = globs(&DOCS, d.also.iter().chain(&d.generated));
    let records = globs(&RECORDS, &d.records.0);
    let agent = globs(&AGENT_TEXT, &d.generated);
    let named: Vec<String> = paths.iter().map(ToString::to_string).collect();
    let docs = walk(root, &named).into_iter().filter(|f| any(&paths, f));
    docs.map(|path| {
        let class = if any(&records, &path) {
            Class::Record
        } else if any(&agent, &path) && !any(&d.written.0, &path) {
            Class::AgentText
        } else {
            Class::Current
        };
        Doc { path, class }
    })
    .collect()
}

pub(crate) fn unlisted(docs: &[Doc], listed: &[Glob]) -> Vec<String> {
    let agent = docs.iter().filter(|d| d.class == Class::AgentText);
    let unlisted = agent.filter(|d| !any(listed, &d.path));
    unlisted
        .map(|d| format!("{}: agent text is not listed as generated", d.path))
        .collect()
}

pub(crate) fn unmatched(d: &DocsConfig, docs: &[Doc]) -> Vec<String> {
    let records = d.records.0.iter().map(|g| ("records", g));
    let excuses = records.chain(d.written.0.iter().map(|g| ("written", g)));
    let none = excuses.filter(|(_, g)| !docs.iter().any(|doc| g.matches(&doc.path)));
    none.map(|(table, g)| format!("[docs.{table}] `{g}` matches no file"))
        .collect()
}

#[cfg(test)]
mod tests;
