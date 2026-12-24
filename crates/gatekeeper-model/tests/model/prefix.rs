use gatekeeper_model::{FailLines, Prefix};
use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::Error;

fn claim(prefix: &str, span: &str) -> Option<String> {
    let p = Prefix::try_from(prefix.to_owned()).ok()?;
    p.claim(span).map(str::to_owned)
}

#[test]
fn a_prefix_claims_the_word_after_it() {
    let cases = [
        ("tool {name}", "tool spawn --dry-run <f>", Some("spawn")),
        ("tool {name}", "tool queue", Some("queue")),
        ("--{name}", "--dry-run", Some("dry-run")),
        (
            "[limits] {name}",
            "[limits] stall_minutes = 30",
            Some("stall_minutes"),
        ),
        ("core/{name}", "core/pr-body.", Some("pr-body")),
        ("tool {name}", "tool 2fa", Some("2fa")),
        ("tool {name}", "tool <verb>", None),
        ("tool {name}", "tool …", None),
        ("tool {name}", "tool *", None),
        ("tool {name}", "tool --flag", None),
        ("tool {name}", "tool ", None),
        ("tool {name}", "cargo build --locked", None),
        ("tool {name}", "./tool spawn", None),
    ];
    for (prefix, span, want) in cases {
        assert_eq!(claim(prefix, span).as_deref(), want, "{prefix} on {span}");
    }
}

#[test]
fn a_fail_lines_of_zero_is_a_config_error() {
    let number = FailLines::deserialize(0_u64.into_deserializer());
    let word = FailLines::deserialize("0".into_deserializer());
    for got in [number, word] {
        let err: Error = got.unwrap_err();
        assert_eq!(
            err.to_string(),
            "fail_lines is a count above 0 or \"all\", not `0`"
        );
    }
    let one: Result<FailLines, Error> = FailLines::deserialize(1_u64.into_deserializer());
    assert_eq!(one, Ok(FailLines::First(1)));
}
