use super::members;
use crate::{Result, fs};
use gatekeeper_model::Glob;
use std::collections::BTreeSet;
use std::path::Path;

fn local_packages(text: &str) -> impl Iterator<Item = &str> {
    text.split(".package(").skip(1).filter_map(|rest| {
        let call = rest.split(')').next()?;
        call.split_once("path:")?.1.split('"').nth(1)
    })
}

fn join(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| *p != ".").collect();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => parts.truncate(parts.len().checked_sub(1)?),
            name => parts.push(name),
        }
    }
    Some(if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    })
}

pub(super) fn read(root: &Path) -> Result<Vec<(String, BTreeSet<String>)>> {
    let anywhere = Glob::try_from("**".to_owned())?;
    let mut dirs = members(root, &[anywhere], &[], "Package.swift");
    if root.join("Package.swift").is_file() {
        dirs.push(".".to_owned());
    }
    dirs.into_iter()
        .map(|dir| {
            let text = fs::read(&root.join(&dir).join("Package.swift"))?;
            let needs = local_packages(&text).filter_map(|rel| join(&dir, rel));
            Ok((dir.clone(), needs.collect()))
        })
        .collect()
}
