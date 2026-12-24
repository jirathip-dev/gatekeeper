use super::*;

#[test]
fn a_leg_s_artifacts_are_its_own_or_its_numbered_shards() {
    for (name, own) in [
        ("gates-rust", true),
        ("gates-rust-1", true),
        ("gates-rust-12", true),
        ("gates-rust-", false),
        ("gates-rust-x", false),
        ("gates-rust-1x", false),
        ("gates-rusty", false),
        ("gates-core", false),
        ("rust", false),
    ] {
        assert_eq!(of_leg(name, "rust"), own, "{name}");
    }
}
