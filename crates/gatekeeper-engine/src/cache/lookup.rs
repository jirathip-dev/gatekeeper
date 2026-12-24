use super::Results;
use crate::Result;
use gatekeeper_model::{Hit, Key, KeyParts, ProjectCache, Record, Refusal, Tier};
use sha2::{Digest, Sha256};

fn judge(
    tier: Tier,
    key: &Key,
    parts: &KeyParts,
    record: &Record,
    res: &Results,
) -> Option<Refusal> {
    let max_age = u64::from(res.config.max_age_days.get()) * 86_400;
    let age = res.now.saturating_sub(record.proof.at);
    match () {
        () if record.parts != *parts => Some(Refusal::PartsDiffer),
        () if record.key != *key => Some(Refusal::KeyMismatch),
        () if record.proof.tier != tier => Some(Refusal::WrongTier),
        () if age > max_age => Some(Refusal::Expired),
        () => None,
    }
}

fn sampled(key: &Key, res: &Results) -> bool {
    let digest = Sha256::digest(format!("{}{}", key.0, res.salt));
    let mut word = [0u8; 4];
    word.copy_from_slice(digest.get(..4).unwrap_or(&[0; 4]));
    u32::from_be_bytes(word) % res.config.recheck == 0
}

pub(super) fn lookup(
    key: &Key,
    parts: &KeyParts,
    found: impl Iterator<Item = (Tier, Result<Record>)>,
    res: &Results,
) -> (Option<Tier>, ProjectCache) {
    let mut refused = None;
    for (tier, record) in found {
        let record = record.map_err(|_| Refusal::Unreadable);
        match record.and_then(|r| judge(tier, key, parts, &r, res).map_or(Ok(r), Err)) {
            Ok(r) if sampled(key, res) => return (Some(tier), ProjectCache::Rechecked(r.proof)),
            Ok(Record { proof, took, .. }) => {
                return (Some(tier), ProjectCache::Cached(Hit { proof, took }));
            }
            Err(why) => _ = refused.get_or_insert((tier, why)),
        }
    }
    refused.map_or((None, ProjectCache::Ran), |(tier, why)| {
        (Some(tier), ProjectCache::Refused(why))
    })
}

#[cfg(kani)]
#[path = "../../tests/proofs/lookup.rs"]
mod proofs;
