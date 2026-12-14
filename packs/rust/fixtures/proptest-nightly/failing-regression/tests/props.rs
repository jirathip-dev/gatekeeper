use proptest::prelude::*;

proptest! {
    #[test]
    fn prop_never_the_saved_value(a: u32) {
        prop_assert_ne!(a, 1_600_652_092);
    }
}
