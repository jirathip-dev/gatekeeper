use crate::support::{CONFIG, OK, gk, repo};

#[test]
fn pr_speed_refuses_an_unknown_rule_in_its_allow_list() {
    let config = format!(
        "{CONFIG}\n[core.pr_speed]\nallow = [{{ gate = \"ok\", rule = \"slow\", why = \"x\" }}]\n"
    );
    let root = repo("pr-speed-rule", &config, &[("ok", OK)]);
    let (code, out) = gk(&root, &["check"], &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("unknown variant `slow`"), "{out}");
}
