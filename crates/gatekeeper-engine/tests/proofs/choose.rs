use super::{Lookup, choose};
use gatekeeper_model::{Refusal, Tier};

const TIERS: [Tier; 3] = [Tier::PullRequest(1), Tier::Integration, Tier::Host];

#[kani::proof]
#[kani::unwind(5)]
fn a_lookup_hits_only_on_the_first_trusted_record_and_not_on_a_recheck() {
    let there: [bool; 3] = kani::any();
    let records: [Option<u8>; 3] = kani::any();
    let recheck: bool = kani::any();
    let trusted = |r: &u8| r % 2 == 0;
    let found = (0..3).filter(|i| there[*i]).map(|i| (TIERS[i], records[i]));
    let refusal = |_, r: &u8| (!trusted(r)).then_some(Refusal::Expired);
    let good = |i: &usize| there[*i] && records[*i].is_some_and(|r| trusted(&r));
    let first = (0..3).find(good);
    match choose(found, refusal, || recheck) {
        Lookup::Hit(r) => assert!(!recheck && first.and_then(|i| records[i]) == Some(r)),
        Lookup::Recheck(tier, r) => {
            assert!(recheck && first.and_then(|i| records[i]) == Some(r));
            assert!(first.map(|i| TIERS[i]) == Some(tier));
        }
        Lookup::Refused(tier, _) => {
            let refused = (0..3).find(|i| there[*i]).map(|i| TIERS[i]);
            assert!(first.is_none() && refused == Some(tier));
        }
        Lookup::Miss => assert!(there == [false; 3]),
    }
}
