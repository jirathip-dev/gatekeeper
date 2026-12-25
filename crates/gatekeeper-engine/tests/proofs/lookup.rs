use super::{Results, judge};
use crate::cache::{Ident, Inputs};
use gatekeeper_model::{
    CacheConfig, GateId, Key, KeyParts, Millis, PackId, Proof, PullRequests, Record, Shard, Tier,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::PathBuf;

fn tier() -> Tier {
    match kani::any::<u8>() {
        0 => Tier::Integration,
        1 => Tier::Host,
        _ => Tier::PullRequest(kani::any()),
    }
}

fn key() -> Key {
    Key(if kani::any() { "a" } else { "b" }.to_owned())
}

fn parts() -> Option<KeyParts> {
    Some(KeyParts {
        schema: kani::any(),
        engine: String::new(),
        gate: GateId::new(PackId::Core, "a")?,
        gate_file: String::new(),
        shard: Shard::ONE,
        projects: Vec::new(),
        platform: String::new(),
        versions: BTreeMap::new(),
        tools: BTreeMap::new(),
        inputs: String::new(),
        files: None,
    })
}

fn record() -> Option<Record> {
    Some(Record {
        key: key(),
        parts: parts()?,
        proof: Proof {
            tier: tier(),
            at: kani::any(),
            commit: None,
        },
        took: Millis(kani::any()),
    })
}

fn results() -> Results {
    Results {
        store: PathBuf::new(),
        read: Vec::new(),
        write: None,
        config: CacheConfig {
            recheck: NonZeroU32::MIN,
            max_age_days: kani::any(),
            pull_requests: PullRequests::Own,
        },
        now: kani::any(),
        salt: String::new(),
        ident: Ident {
            engine: String::new(),
            platform: String::new(),
            probes: RefCell::default(),
        },
        inputs: Inputs::default(),
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn only_a_matching_fresh_record_is_trusted() {
    let (res, key, at) = (results(), key(), tier());
    let (Some(parts), Some(record)) = (parts(), record()) else {
        return;
    };
    let trusted = judge(at, &key, &parts, &record, &res).is_none();
    let most = u64::from(res.config.max_age_days.get()) * 86_400;
    let fresh = res.now <= record.proof.at || res.now - record.proof.at <= most;
    let same = record.key == key && record.parts == parts && record.proof.tier == at;
    assert!(trusted == (same && fresh));
    std::mem::forget((res, key, parts, record));
}
