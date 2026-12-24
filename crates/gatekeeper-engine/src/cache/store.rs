use crate::{Result, fs};
use gatekeeper_model::{GateReport, Key, KeyParts, Millis, Outcome, Proof, Record, Tier};
use std::path::{Path, PathBuf};

pub(crate) struct Ran(Record);

impl Ran {
    pub(crate) fn of(
        report: &GateReport,
        took: Millis,
        key: Key,
        parts: KeyParts,
        proof: Proof,
    ) -> Option<Ran> {
        matches!(report.outcome, Outcome::Passed { .. }).then(|| {
            Ran(Record {
                key,
                parts,
                proof,
                took,
            })
        })
    }
}

fn path(store: &Path, tier: Tier, key: &Key) -> PathBuf {
    store.join(tier.to_string()).join(format!("{}.json", key.0))
}

pub(crate) fn read(store: &Path, tier: Tier, key: &Key) -> Option<Result<Record>> {
    let path = path(store, tier, key);
    path.is_file().then(|| fs::json(&path))
}

pub(crate) fn write(store: &Path, Ran(record): &Ran) -> Result<()> {
    let to = path(store, record.proof.tier, &record.key);
    let part = to.with_extension("part");
    fs::write_json(&part, record)?;
    fs::rename(&part, &to)
}

pub(crate) fn remove(store: &Path, tier: Tier, key: &Key) {
    std::fs::remove_file(path(store, tier, key)).ok();
}
