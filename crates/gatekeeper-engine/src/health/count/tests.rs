use super::*;

fn config(toml: &str) -> TestsConfig {
    toml::from_str(toml).expect("config")
}

fn named(path: &str, config: &TestsConfig) -> &'static str {
    match counted(path, config) {
        None => "none",
        Some(Side::Test) => "test",
        Some(Side::Src) => "src",
        Some(Side::SrcThenTestTail) => "tail",
    }
}

#[test]
fn a_file_counts_on_the_side_its_name_and_folder_say() {
    let plain = TestsConfig::default();
    let each = [
        ("a/src/lib.rs", "tail"),
        ("a/src/tests.rs", "test"),
        ("a/tests/it.rs", "test"),
        ("a/benches/b.rs", "test"),
        ("web/a.ts", "src"),
        ("web/a.d.ts", "none"),
        ("web/tests/a.d.ts", "none"),
        ("web/a.test.ts", "test"),
        ("web/a.spec.tsx", "test"),
        ("web/__tests__/a.ts", "test"),
        ("web/tests/a.mts", "test"),
        ("e2e/a.cts", "test"),
        ("App/View.swift", "src"),
        ("AppTests/ViewTest.swift", "test"),
        ("README.md", "none"),
        ("justfile", "none"),
    ];
    for (path, want) in each {
        assert_eq!(named(path, &plain), want, "{path}");
    }
}

#[test]
fn the_config_moves_a_file_to_a_side_or_out() {
    let config = config(
        "src = [\"kit/tests/**\"]\ntest = [\"stand/**\"]\nexclude = [\"kit/tests/gen.rs\"]\n",
    );
    assert_eq!(named("kit/tests/a.rs", &config), "src");
    assert_eq!(named("stand/a.rs", &config), "test");
    assert_eq!(named("kit/tests/gen.rs", &config), "none");
    assert_eq!(named("other/a.rs", &config), "tail");
}

#[test]
fn bug_487_a_named_file_of_any_kind_counts_and_is_never_read_as_code() {
    let config = config("src = [\"gpu/**/*.wgsl\"]\ntest = [\"t/*\"]\nexclude = [\"gpu/gen/*\"]\n");
    let each = [
        ("gpu/src/blur.wgsl", "src"),
        ("t/blur.wgsl", "test"),
        ("t/web.d.ts", "test"),
        ("other/blur.wgsl", "none"),
        ("gpu/gen/blur.wgsl", "none"),
    ];
    for (path, want) in each {
        assert_eq!(named(path, &config), want, "{path}");
        assert!(side(path, &config).is_none(), "{path}");
    }
}

#[test]
fn a_tail_starts_at_its_cfg_test_line_and_blank_lines_never_count() {
    let text = "fn a() {}\n\nfn b() {}\nfn c() {}\n  #[cfg(test)]\nmod tests {\n   \n}\n";
    let count = |side| {
        let l = lines(side, text);
        (l.src, l.test)
    };
    assert_eq!(count(Side::SrcThenTestTail), (3, 3));
    assert_eq!(count(Side::Src), (6, 0));
    assert_eq!(count(Side::Test), (0, 6));
}
