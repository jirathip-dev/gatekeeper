use fixture::add;
use proptest::prelude::*;

proptest! {
    #[test]
    fn prop_add_commutes(a: u32, b: u32) {
        prop_assert_eq!(add(a, b), add(b, a));
    }
}
