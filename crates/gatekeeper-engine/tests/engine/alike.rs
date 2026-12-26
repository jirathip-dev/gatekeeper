use crate::shell::Shell;
use gatekeeper_engine::Result;
use gatekeeper_engine::packs::configured;
use gatekeeper_engine::programs::{Call, Host as Machine, Programs};
use gatekeeper_engine::repo::{Checkout, Files, Git, Memory, Repo, Side};
use gatekeeper_engine::selftest::{self, Base, Bench, each};
use gatekeeper_model::{Gate, Glob, Host, Platform};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Answers = Vec<(String, String)>;

fn diff(text: &str) -> String {
    let kept = text.lines().filter(|l| !l.starts_with("index "));
    let hunk = |l: &str| {
        let place = l.strip_prefix("@@ ").and_then(|l| l.split_once(" @@"));
        place.map_or_else(|| l.to_owned(), |(place, _)| format!("@@ {place} @@"))
    };
    kept.map(hunk).collect::<Vec<_>>().join("\n")
}

fn paths(repo: &dyn Repo, base: &str, all: bool) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = ["no/such/file", "target/x"].map(str::to_owned).into();
    if all {
        found.extend(repo.files(Files::Untracked).unwrap_or_default());
        found.extend(["only-here", "other.log", "staged"].map(str::to_owned));
    }
    let changed = repo.changes(base, Side::Head, "").unwrap_or_default();
    found.extend(changed.into_iter().map(|(_, p)| p));
    found
}

fn sorted(list: Result<Vec<String>>) -> String {
    let list = list.map(|l| l.into_iter().collect::<BTreeSet<_>>());
    format!("{:?}", list.map_err(|_| "an error"))
}

fn marks(all: Result<Vec<(String, String)>>) -> String {
    let each = all.map(|a| a.into_iter().map(|(m, p)| format!("{m} {p}")).collect());
    sorted(each)
}

fn now(repo: &dyn Repo, all: bool) -> Answers {
    let entries = repo.entries().map(|all| {
        let ids: BTreeMap<String, String> = all.iter().cloned().rev().collect();
        let first = |id: &String| ids.iter().find(|(_, other)| *other == id);
        let mode = |id: &str| id.split(' ').next().map(str::to_owned);
        let each = all.iter().map(|(path, id)| {
            let twin = first(id).map(|(path, _)| path);
            format!("{path} {:?} as {twin:?}", mode(id))
        });
        each.collect()
    });
    let mut said = Answers::new();
    if all {
        said.push(("tracked".into(), sorted(repo.files(Files::Tracked))));
        said.push(("untracked".into(), sorted(repo.files(Files::Untracked))));
        for dir in ["", "docs", "names", "ci/a.d"] {
            said.push((format!("inside {dir}"), sorted(repo.inside(dir))));
        }
    }
    said.extend([
        ("is_top".into(), repo.is_top().to_string()),
        ("both".into(), sorted(repo.files(Files::Both))),
        ("entries".into(), sorted(entries)),
        ("status".into(), marks(repo.status())),
        ("clean_head".into(), format!("{:?}", repo.clean_head())),
        ("head".into(), format!("{:?}", repo.head().ok())),
        ("branch".into(), format!("{:?}", repo.branch())),
    ]);
    said
}

fn since(repo: &dyn Repo, base: &str, all: bool) -> Answers {
    let mut said = Answers::new();
    let mut say = |what: String, answer: String| said.push((what, answer));
    let few = |all_of: usize| if all { all_of } else { 1 };
    for revs in [["HEAD", base], [base, "HEAD"], ["HEAD", "no-such"]] {
        let best = all.then(|| repo.merge_base(&revs).ok());
        say(format!("merge_base {revs:?}"), format!("{best:?}"));
    }
    for dir in ["", ".gatekeeper", "docs/"].iter().take(few(3)) {
        let on = |side| marks(repo.changes(base, side, dir));
        say(format!("changes head {dir}"), on(Side::Head));
        say(format!("changes worktree {dir}"), on(Side::Worktree));
    }
    for renames in [false, true].iter().copied().take(few(2)) {
        let text = repo.diff(base, renames).map(|d| diff(&d));
        say(format!("diff {renames}"), format!("{:?}", text.ok()));
    }
    for rev in ["HEAD", base, "HEAD~1", "no-such"].iter().take(few(4)) {
        say(format!("commit {rev}"), format!("{:?}", repo.commit(rev)));
        for dir in ["ci/", ".gatekeeper/", "no/"].iter().take(few(3)) {
            say(format!("dir {rev} {dir}"), sorted(repo.dir(rev, dir)));
        }
    }
    say("log".into(), format!("{:?}", repo.log(base).ok()));
    for dir in [".", "ci/", ".gatekeeper"].iter().take(few(3)) {
        let added = repo.added(base, dir);
        let added = added.map(|a| a.into_iter().map(|a| format!("{a:?}")).collect());
        say(format!("added {dir}"), sorted(added));
    }
    for path in paths(repo, base, all) {
        let blob = repo.blob("HEAD", &path).ok();
        say(format!("blob {path}"), format!("{blob:?}"));
        let staged = all.then(|| repo.show("", &path));
        say(format!("show index {path}"), format!("{staged:?}"));
        say(format!("ignored {path}"), repo.ignored(&path).to_string());
    }
    said
}

fn answers(repo: &dyn Repo, base: &str, all: bool) -> Answers {
    let mut names = vec![(base.to_owned(), "BASE".to_owned())];
    let fork = repo.merge_base(&[base, "HEAD"]).into_iter();
    names.extend(fork.map(|sha| (sha, "FORK".to_owned())));
    let log = repo.log(base).unwrap_or_default().into_iter().enumerate();
    names.extend(log.map(|(i, c)| (c.sha, format!("C{i}"))));
    let mut said = [now(repo, all), since(repo, base, all)].concat();
    for (what, answer) in &mut said {
        for (sha, name) in &names {
            *what = what.replace(sha, name);
            *answer = answer.replace(sha, name).replace(&sha[..7], name);
        }
    }
    said
}

fn unlike(git: &Answers, memory: &Answers) -> Vec<String> {
    let map = |a: &Answers| a.iter().cloned().collect::<BTreeMap<_, _>>();
    let (git, memory) = (map(git), map(memory));
    let asked: BTreeSet<&String> = git.keys().chain(memory.keys()).collect();
    let mut found = Vec::new();
    for what in asked {
        let (git, memory) = (git.get(what), memory.get(what));
        if git != memory {
            found.push(format!("{what}\n  git    {git:?}\n  memory {memory:?}"));
        }
    }
    found
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clean");
    }
    fs::create_dir_all(&dir).expect("dir");
    dir
}

fn bench(dir: &Path, checkout: Empty) -> Bench {
    Bench {
        host: Host::Lane,
        platform: Platform::Linux,
        cache: dir.join("cache"),
        tools: BTreeMap::new(),
        programs: Arc::new(Shell::default()),
        checkout,
    }
}

type Empty = fn(&Gate, &Path) -> Arc<dyn Checkout>;

type Based = (Gate, [Base; 2]);

const KINDS: [(&str, Empty); 2] = [
    ("git", |_, dir| Arc::new(Git::at(dir))),
    ("memory", |_, dir| Arc::new(Memory::at(dir))),
];

fn case((gate, bases): &Based, name: Option<&str>, dir: &Path) -> Vec<String> {
    let [git, memory] = [0, 1].map(|i| {
        let (kind, checkout) = KINDS[i];
        let out = dir.join(kind);
        let cx = selftest::case_ctx(&bases[i], (gate, name), &out, &bench(dir, checkout));
        let cx = cx.expect("case");
        answers(&*cx.repo, cx.base.as_deref().expect("a base"), false)
    });
    unlike(&git, &memory)
}

#[test]
#[ignore = "asks the host's git about each fixture case; `local/repo-alike` runs it"]
fn git_and_memory_answer_alike_for_every_fixture_case() {
    let dir = scratch("alike-cases");
    let config = "packs = [\"core\", \"rust\", \"swift\", \"ts\", \"supabase\"]\nintegration = \"main\"\npin = \"checkout\"\n";
    let config = toml::from_str(config).expect("config");
    let gates: Vec<Based> = configured(&config, &dir)
        .expect("gates")
        .into_iter()
        .filter(selftest::reads)
        .map(|gate| {
            let bases = KINDS.map(|(kind, checkout)| {
                let bench = bench(&dir, checkout);
                selftest::pack_base(&gate, &dir.join(kind), &bench).expect("base")
            });
            (gate, bases)
        })
        .collect();
    let cases: Vec<(&Based, Option<&str>)> = gates
        .iter()
        .flat_map(|g| {
            let named = selftest::cases(&g.0).into_iter().map(Some);
            named.chain([None]).map(move |c| (g, c))
        })
        .collect();
    let found = each(&cases, |(gate, name)| {
        let unlike = case(gate, *name, &dir);
        unlike
            .into_iter()
            .map(|u| format!("{}/{}: {u}", gate.0.id, name.unwrap_or("clean")))
            .collect::<Vec<_>>()
    });
    let found = found.concat();
    assert!(cases.len() > 200, "{} cases", cases.len());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

const NAMES: [&str; 7] = [
    "a b",
    "caf\u{e9} \u{e0b}",
    "d\"e",
    "f \"g\"",
    "h\\i",
    "j\tk\nl",
    "m\u{1}\u{e9}\u{7f}",
];

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, text).expect("write");
}

fn based(repo: &dyn Checkout, root: &Path) -> String {
    let write = |path: &str, text: &str| put(root, path, text);
    repo.init("main").expect("init");
    write(".gitignore", "target/\n*.log\n!kept.log\n/only-here\n");
    write("ci/a.d/one.toml", "one = 1\n");
    write("docs/a b.md", "alpha\nbeta\nbeta\ngamma\n");
    write("src/lib.rs", "fn a() {\n    1;\n}\n\nfn b() {\n    2;\n}\n");
    for name in NAMES {
        write(&format!("names/{name}"), "one\n");
    }
    write(" lead", "one\n");
    write("no-end", "last line");
    write("gone", "gone\n");
    write("bin", "a\0b");
    write(
        "docs/moved.md",
        &"a line that stays\nand another\n".repeat(4),
    );
    write("docs/staged.md", "moved in the index\n");
    repo.add("").expect("add");
    repo.save("base\n\nBody of the base.", false).expect("base")
}

fn filled(repo: &dyn Checkout, root: &Path) -> String {
    let write = |path: &str, text: &str| put(root, path, text);
    let base = based(repo, root);
    write(
        "src/lib.rs",
        "fn a() {\n    1;\n}\n\nfn c() {\n    3;\n}\n\nfn b() {\n    2;\n}\n",
    );
    write("docs/a b.md", "alpha\nbeta\nbeta\nbeta\ngamma\ndelta\n");
    for name in NAMES {
        write(&format!("names/{name}"), "one\ntwo\n");
        write(&format!("ci/{name}"), "new\n");
    }
    write("no-end", "last line\n");
    write("ci/a.d/two.toml", "two = 2\n");
    fs::set_permissions(
        root.join("ci/a.d/one.toml"),
        fs::Permissions::from_mode(0o755),
    )
    .expect("chmod");
    fs::remove_file(root.join("gone")).expect("rm");
    fs::remove_file(root.join("docs/moved.md")).expect("rm");
    write(
        "ci/moved.md",
        &("a line that stays\nand another\n".repeat(4) + "and a new one\n"),
    );
    repo.add("").expect("add");
    repo.save("change the\nfiles\n\nFixes: nothing", false)
        .expect("change");
    repo.switch("feature/x").expect("switch");
    write("late.toml", "late = 1\n");
    repo.add("late.toml").expect("add");
    repo.save("late", false).expect("late");
    repo.point("refs/remotes/origin/main", Some("HEAD~1"))
        .expect("point");
    write("kept.log", "kept\n");
    write("other.log", "ignored\n");
    write("target/x", "ignored\n");
    write("only-here", "ignored\n");
    write("docs/only-here", "not ignored\n");
    write("bin", "a\0c");
    write("staged", "staged\n");
    repo.add("staged").expect("add");
    fs::rename(root.join("docs/staged.md"), root.join("docs/to.md")).expect("mv");
    repo.add("docs/staged.md").expect("add");
    repo.add("docs/to.md").expect("add");
    write("staged", "staged\nand edited\n");
    write(" lead", "two\n");
    write("  new lead", "new\n");
    base
}

#[test]
#[ignore = "asks the host's git some hundred questions; `local/repo-alike` runs it"]
fn git_and_memory_answer_alike_for_a_repo_with_each_kind_of_change() {
    let dir = scratch("alike-one");
    let on = |name: &str| {
        let root = dir.join(name);
        fs::create_dir_all(&root).expect("dir");
        root
    };
    let (real, kept) = (on("git"), on("memory"));
    let (git, memory) = (Git::at(&real), Memory::at(&kept));
    let bases = [filled(&git, &real), filled(&memory, &kept)];
    let found = unlike(
        &answers(&git, &bases[0], true),
        &answers(&memory, &bases[1], true),
    );
    assert!(found.is_empty(), "{}", found.join("\n"));
}

fn modules(source: &str) -> BTreeSet<String> {
    let after = source.split("crate::").skip(1);
    let names = after.flat_map(|text| match text.strip_prefix('{') {
        Some(list) => list.split('}').next().unwrap_or(list).split(',').collect(),
        None => vec![text],
    });
    let first = |name: &str| {
        let name = name.trim();
        let end = name.find(|c: char| !c.is_alphanumeric() && c != '_');
        name[..end.unwrap_or(name.len())].to_owned()
    };
    let each = names.map(first);
    each.filter(|n| n.starts_with(char::is_lowercase)).collect()
}

#[test]
fn the_gate_runs_when_a_module_the_answers_come_through_changes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| fs::read_to_string(root.join(path)).expect("read");
    let gate: toml::Value =
        toml::from_str(&read(".gatekeeper/gates/repo-alike.toml")).expect("gate");
    let paths: Vec<Glob> = gate["paths"].clone().try_into().expect("paths");
    let src = "crates/gatekeeper-engine/src";
    let parts = fs::read_dir(root.join(src).join("repo")).expect("repo");
    let parts = parts.map(|e| e.expect("entry").path());
    let texts = parts
        .filter(|p| p.is_file())
        .map(|p| fs::read_to_string(p).expect("read"));
    let text = texts.collect::<String>() + &read(&format!("{src}/repo.rs"));
    let mut through: Vec<String> = modules(&text)
        .into_iter()
        .map(|m| format!("{src}/{m}.rs"))
        .collect();
    assert!(through.contains(&format!("{src}/runner.rs")), "{through:?}");
    if text.contains("gatekeeper_model::Glob") {
        through.push("crates/gatekeeper-model/src/glob.rs".to_owned());
    }
    through.retain(|path| !paths.iter().any(|p| p.matches(path)));
    assert!(through.is_empty(), "no path of the gate names {through:?}");
}

const LINES: [&str; 13] = [
    "echo boom; exit 3",
    "true && echo yes || echo no; false || echo 'after a fail'",
    "false && echo never; echo \"code goes on\"",
    "printf '%s\\n' \"$@\" > args.txt; cat args.txt",
    "for f in one 'two three' $LIST; do echo \"[$f]\"; done",
    "mkdir -p a/b && touch a/b/c && [ -f a/b/c ] && [ ! -e a/d ] && echo made",
    "echo one > out.txt; echo two >> out.txt; cat out.txt; rm out.txt; test -f out.txt",
    "cat no-such-file; echo then",
    "printf 'a%sb%%\\t%s\\n' 1 2 3 4",
    "echo $LIST \"$LIST\" '$LIST' \"${LIST}s\"",
    "echo $UNSET\"$UNSET\"end; exit",
    "sh s.sh here && echo never; exit 5",
    "seq -f 'n%g' 3; [ a = a ] && [ a != b ] && [ -z \"\" ] && [ -n x ] && [ -d . ]",
];

const SCRIPT: &str = "#!/bin/sh\necho in \"$1\"\nexit 4\n";

#[test]
fn the_stand_in_shell_answers_what_the_hosts_sh_answers() {
    let dir = scratch("alike-shell");
    let env = [("LIST".to_owned(), "x  y".to_owned())];
    let shell = Shell::default();
    fs::write(dir.join("s.sh"), SCRIPT).expect("script");
    for (i, line) in LINES.into_iter().enumerate() {
        let args = ["-c", line, "sh", "first arg", "second"].map(str::to_owned);
        let on = |name: &str, programs: &dyn Programs| {
            let cwd = dir.join(format!("{name}-{i}"));
            fs::create_dir_all(&cwd).expect("dir");
            fs::write(cwd.join("s.sh"), SCRIPT).expect("script");
            let call = Call {
                program: "sh",
                args: &args,
                cwd: &cwd,
                env: &env,
                group: false,
            };
            let out = programs.output(&call).expect("runs");
            let failed = !out.stderr.is_empty();
            (
                out.status.code(),
                String::from_utf8(out.stdout).expect("text"),
                failed,
            )
        };
        assert!(shell.knows(line, &dir), "left to the host: {line}");
        assert_eq!(on("sh", &Machine), on("stand-in", &shell), "{line}");
    }
}
