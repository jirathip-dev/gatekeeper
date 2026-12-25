use super::{Scoped, decide};
use gatekeeper_model::{
    Capability, Date, Decision, Filter, Gate, GateId, Graph, Host, PackId, Platform, Secs, Shards,
    Skip, Trigger, Weekday, When, Widened,
};
use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

fn when() -> When {
    if kani::any() {
        When::Always
    } else {
        When::Nightly
    }
}

fn weekday() -> Option<Weekday> {
    match kani::any::<u8>() {
        0 => Some(Weekday::Monday),
        1 => Some(Weekday::Tuesday),
        2 => Some(Weekday::Wednesday),
        3 => Some(Weekday::Thursday),
        4 => Some(Weekday::Friday),
        5 => Some(Weekday::Saturday),
        6 => Some(Weekday::Sunday),
        _ => None,
    }
}

fn need() -> Option<Capability> {
    match kani::any::<u8>() {
        0 => Some(Capability::Containers),
        1 => Some(Capability::PrivateNames),
        2 => Some(Capability::Coverage),
        3 => Some(Capability::QuietHost),
        _ => None,
    }
}

fn gate(id: GateId, need: Option<Capability>) -> Gate {
    let mut needs = BTreeSet::new();
    if let Some(need) = need {
        needs.insert(need);
    }
    Gate {
        id,
        about: String::new(),
        fix: String::new(),
        budget: Secs(1),
        platform: Platform::Any,
        setup: BTreeSet::new(),
        needs,
        steps: Vec::new(),
        paths: Vec::new(),
        projects: Vec::new(),
        leg: String::new(),
        shards: Shards::default(),
        uploads: Vec::new(),
        rule: Vec::new(),
        versions: Vec::new(),
        cache: true,
        select: None,
        coverage: None,
        timed: None,
        when: when(),
        weekday: weekday(),
        law: None,
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn a_gate_that_reads_everything_skips_only_for_its_schedule_or_host() {
    let Some(id) = GateId::new(PackId::Core, "a") else {
        return;
    };
    let need = need();
    let gate = gate(id.clone(), need);
    let day: u8 = kani::any();
    let day = Date::utc(SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from(day) * 86_400));
    let filter = Filter {
        gate: kani::any::<bool>().then_some(id),
        when: when(),
        today: kani::any::<bool>().then_some(day),
        trigger: if kani::any() {
            Trigger::Everything(Widened::Forced)
        } else {
            Trigger::Change(BTreeSet::new())
        },
        ..Filter::default()
    };
    let host = if kani::any() {
        Host::Lane
    } else {
        Host::Ci {
            warm_cache: kani::any(),
        }
    };
    let graph = Graph::default();
    let cx = Scoped {
        hosts: &|_| Host::Lane,
        graph: &graph,
        filter: &filter,
        affected: None,
        ignore: None,
    };
    let decision = decide(&gate, host, &cx, (None, &[]));
    let another_day = gate.weekday.is_some_and(|w| w != day.weekday());
    let off_day = another_day && filter.gate.is_none() && filter.today.is_some();
    let remote = need.is_some_and(|n| n != Capability::PrivateNames) && host == Host::Lane;
    match decision {
        Decision::Run => assert!(gate.when == filter.when && !off_day && !remote),
        Decision::Skip(Skip::Nightly | Skip::NotNightly) => assert!(gate.when != filter.when),
        Decision::Skip(Skip::NotItsDay(_)) => assert!(off_day),
        Decision::Skip(Skip::CiOnly(_)) => assert!(remote),
        _ => unreachable!(),
    }
    std::mem::forget((gate, filter, graph));
}
