use super::*;
use crate::testing::{Dir, lane};
use std::cell::OnceCell;

const STUB: &str = "#!/bin/sh\n[ -f installed ] && issues='[]' || issues='[{\"file\":\"a.ts\",\"unlisted\":[{\"name\":\"left-pad\"}]}]'\necho \"{\\\"issues\\\":$issues}\"\n";

#[test]
fn bug_327_knip_reads_the_repo_after_its_install() {
    let dir = Dir::of("knip-327", &[("knip", STUB)]);
    runner::ok("chmod", &["+x", "knip"], dir.path()).expect("chmod");
    let mut cx = lane(&dir);
    cx.tools.insert("knip".to_owned(), dir.path().join("knip"));
    let mut found = |install: &str| {
        let ts = format!("projects = [\".\"]\ninstall = \"{install}\"");
        cx.config.ts = Some(toml::from_str(&ts).expect("ts"));
        run(&cx.check(dir.path(), &OnceCell::new(), &[])).map_err(|e| e.0)
    };
    let missing = vec!["a.ts: unlisted: left-pad".to_owned()];
    assert_eq!(found("true"), Ok(missing));
    assert_eq!(found("touch installed"), Ok(vec![]));
    let failed = "[ts] install `exit 3` failed: ".to_owned();
    assert_eq!(found("exit 3"), Err(failed));
}
