use crate::Tenths;

#[kani::proof]
fn coverage_is_full_only_when_every_line_is_covered() {
    let (covered, count): (u16, u16) = kani::any();
    let (covered, count) = (u64::from(covered), u64::from(count));
    match Tenths::of(covered, count) {
        None => assert!(count == 0),
        Some(t) => {
            assert!(count > 0 && t.0 <= 1000);
            assert!((t.0 == 1000) == (covered >= count));
        }
    }
}
