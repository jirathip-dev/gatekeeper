use super::Results;
use gatekeeper_model::{Key, KeyParts, Record, Refusal, Tier};
use sha2::{Digest, Sha256};

pub(crate) enum Lookup<R = Record> {
    Miss,
    Refused(Tier, Refusal),
    Hit(R),
    Recheck(Tier, R),
}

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
    found: impl Iterator<Item = (Tier, Option<Record>)>,
    res: &Results,
) -> Lookup {
    let refusal = |tier, record: &Record| judge(tier, key, parts, record, res);
    choose(found, refusal, || sampled(key, res))
}

fn choose<R>(
    found: impl IntoIterator<Item = (Tier, Option<R>)>,
    refusal: impl Fn(Tier, &R) -> Option<Refusal>,
    recheck: impl Fn() -> bool,
) -> Lookup<R> {
    let mut refused = Lookup::Miss;
    for (tier, record) in found {
        let why = match record {
            None => Refusal::Unreadable,
            Some(record) => match refusal(tier, &record) {
                Some(why) => why,
                None if recheck() => return Lookup::Recheck(tier, record),
                None => return Lookup::Hit(record),
            },
        };
        if matches!(refused, Lookup::Miss) {
            refused = Lookup::Refused(tier, why);
        }
    }
    refused
}

#[cfg(kani)]
#[path = "../../tests/proofs/lookup.rs"]
mod proofs;

#[cfg(kani)]
#[path = "../../tests/proofs/choose.rs"]
mod choice;
