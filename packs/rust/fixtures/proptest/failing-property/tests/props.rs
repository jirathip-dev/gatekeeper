use proptest::prelude::*;

proptest! {
    #[test]
    fn prop_stays_small(a: u32) {
        prop_assert!(a < 1000);
    }
}
