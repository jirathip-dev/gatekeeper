use super::{Place, spread, walk};

const PROJECTS: usize = 3;

fn project() -> usize {
    let project = kani::any();
    kani::assume(project < PROJECTS);
    project
}

fn place() -> Place<usize> {
    match kani::any::<u8>() {
        0 => Place::Shared,
        1 => Place::Config,
        2 => Place::Ignored,
        _ => Place::In(project()),
    }
}

fn closed(from: usize, linked: impl Fn(usize, usize) -> bool) -> [bool; PROJECTS] {
    let mut seen = [false; PROJECTS];
    let new = &mut |at| !std::mem::replace(&mut seen[at], true);
    walk(from, &(0..PROJECTS), &linked, new);
    seen
}

#[kani::proof]
#[kani::unwind(5)]
fn a_project_reaches_another_exactly_when_a_change_there_reaches_it() {
    let needs: [[bool; PROJECTS]; PROJECTS] = kani::any();
    let reach = [0, 1, 2].map(|gated| closed(gated, |at, next| needs[at][next]));
    let hit = [0, 1, 2].map(|holder| closed(holder, |at, next| needs[next][at]));
    let mut joined = needs;
    for via in 0..PROJECTS {
        joined[via][via] = true;
        for from in 0..PROJECTS {
            for to in 0..PROJECTS {
                joined[from][to] |= joined[from][via] && joined[via][to];
            }
        }
    }
    for gated in 0..PROJECTS {
        for holder in 0..PROJECTS {
            assert!(reach[gated][holder] == joined[gated][holder]);
            assert!(hit[holder][gated] == joined[gated][holder]);
        }
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn every_changed_file_a_record_covers_selects_its_project() {
    let places = [place(), place()];
    let reach: [bool; PROJECTS] = kani::any();
    let mut hit = [false; PROJECTS];
    let widened = spread(
        places.map(|p| ((), p)),
        &(0..PROJECTS),
        &|_, _| false,
        &mut |at| !std::mem::replace(&mut hit[at], true),
    );
    let covers = |p: &Place<usize>| *p != Place::Config && p.read_by(|root| reach[root]);
    let selected = widened.is_err() || (0..PROJECTS).any(|p| hit[p] && reach[p]);
    assert!(selected == (covers(&places[0]) || covers(&places[1])));
}
