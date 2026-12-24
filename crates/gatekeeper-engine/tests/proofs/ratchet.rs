use super::{ceiling, fits};
use gatekeeper_model::{CountName, Counted, DUPLICATION_STEP, SURFACE_STEP};
use std::fmt::Arguments;

fn said(_: Arguments<'_>) -> String {
    String::new()
}

fn counted() -> Counted {
    let step = if kani::any() {
        SURFACE_STEP
    } else {
        DUPLICATION_STEP
    };
    let n: u32 = kani::any();
    kani::assume(n <= u32::MAX - step);
    Counted {
        name: CountName::duplication(),
        n,
        step,
        unit: "",
        gate: "",
    }
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::stub(std::fmt::format, said)]
fn a_count_passes_only_within_a_step_under_its_ceiling() {
    let c = counted();
    let top: Option<u32> = kani::any();
    let passes = ceiling(&c, top).is_empty();
    assert!(passes == top.is_some_and(|top| c.n <= top && top - c.n < c.step));
}

#[kani::proof]
#[kani::unwind(12)]
#[kani::stub(std::fmt::format, said)]
fn a_written_count_ceiling_passes_its_own_count() {
    let c = counted();
    let top = fits(c.n, c.step);
    assert!(top % c.step == 0);
    assert!(ceiling(&c, Some(top)).is_empty());
}
