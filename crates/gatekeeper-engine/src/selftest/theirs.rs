use crate::repo::Checkout;
use crate::{Error, Result, fs, packs};
use std::path::Path;

pub(super) fn moved_on(
    theirs: &str,
    fork: String,
    dir: &Path,
    repo: &dyn Checkout,
) -> Result<String> {
    if packs::under(theirs).next().is_none() {
        return Ok(fork);
    }
    packs::materialize(theirs, dir)?;
    let tip = super::commit(repo, "the base moved on", false)?;
    repo.point("refs/heads/main", Some(&fork))?;
    for (rel, _) in packs::under(theirs) {
        let path = dir.join(rel);
        match repo.blob(&fork, rel)? {
            Some(text) => fs::write(&path, text)?,
            None => std::fs::remove_file(&path).map_err(|e| Error::at(&path, e))?,
        }
    }
    Ok(tip)
}
