use crate::Lines;
use crate::health::Ceiling;

const GRID: u64 = 5;

fn lines() -> Lines {
    let (test, src): (u8, u8) = kani::any();
    Lines {
        test: u64::from(test),
        src: u64::from(src),
    }
}

#[kani::proof]
fn a_written_ratio_ceiling_holds_its_own_lines() {
    let lines = lines();
    let c = Ceiling::fits(lines);
    assert!(c.holds(lines));
    assert!(c.0 >= 100 && c.0 % GRID == 0);
    assert!(c.0 == 100 || !Ceiling(c.0 - GRID).holds(lines));
}
