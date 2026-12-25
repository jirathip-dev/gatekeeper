use super::*;
use crate::testing::{Dir, gate, lane};
use std::fs;

fn strings(each: &[&str]) -> Vec<String> {
    each.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_tool_s_args_take_the_base_and_the_body_when_there_are_any() {
    let dir = Dir::of("line-args", &[]);
    let mut cx = lane(&dir);
    let args = strings(&["a", "{--base}", "{--pr-body}", "{x}"]);
    assert_eq!(expand(&args, &cx), ["a", "{x}"]);
    cx.base = Some("abc".to_owned());
    cx.pr_body = Some("/b/body.md".into());
    let want = ["a", "--base", "abc", "--pr-body", "/b/body.md", "{x}"];
    assert_eq!(expand(&args, &cx), want);
}

#[test]
fn a_run_line_s_names_are_filled_in() {
    let dir = Dir::of("line-filled", &[]);
    let mut cx = lane(&dir);
    cx.tools = [("mine".to_owned(), "/own/mine".into())].into();
    let gate = gate("core/docs", "run = \"x\"\n");
    let vars: Vars = vec![("{shard}", "1/2".to_owned())];
    let told = |line: &str, cx: &RunCtx| filled(line, &gate, &vars, cx).map_err(|e| e.0);
    let line =
        "{shard} [{--base}] [{pr-body}] {tool:mine} {proptest-cases} {proptest-nightly-cases}";
    let recipe = cx.config.rust.proptest.clone().unwrap_or_default();
    let cases = format!("{} {}", recipe.cases, recipe.nightly_cases);
    let want = format!("1/2 [] [] /own/mine {cases}");
    assert_eq!(told(line, &cx), Ok(want));
    cx.base = Some("abc".to_owned());
    cx.pr_body = Some("body.md".into());
    let want = format!("1/2 [--base abc] [body.md] /own/mine {cases}");
    assert_eq!(told(line, &cx), Ok(want));
    let pack = cx.out.join("pack/core");
    let want = format!("{0}/files {0}/scripts", pack.display());
    assert_eq!(told("{files} {scripts}", &cx), Ok(want));
    let nope = "no pinned tool `nope`".to_owned();
    assert_eq!(told("{tool:nope}", &cx), Err(nope));
}

#[test]
fn a_pack_s_script_folder_is_written_out_under_its_pack() {
    let dir = Dir::of("line-pack", &[]);
    let at = pack_dir(PackId::Ts, "files", dir.path()).expect("pack");
    assert_eq!(at, dir.path().join("pack/ts/files"));
    let there = fs::read_dir(&at).expect("written").count();
    let packed = packs::under("ts/files/").count();
    assert!(there > 0 && packed >= there, "{there} {packed}");
}

#[test]
fn a_pack_s_script_runs_at_the_root_and_its_exit_code_is_told() {
    let dir = Dir::of("line-script", &[]);
    let check = || script(dir.path(), PackId::Supabase, "check.ts", &[]).expect("runs");
    assert_eq!(check(), 0);
    dir.write("supabase/migrations/bad.sql", "select 1;\n");
    assert_eq!(check(), 1);
}
