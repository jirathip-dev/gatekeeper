use proptest::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

static CASES: AtomicU32 = AtomicU32::new(0);

proptest! {
    #[test]
    fn prop_counts_its_cases(_a: u32) {
        let n = CASES.fetch_add(1, Ordering::Relaxed) + 1;
        prop_assert!(n <= 3, "ran more than the 3 cases of the cap");
    }
}
