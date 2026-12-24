use super::*;
use crate::programs::Host;
use crate::testing::{Dir, gate};

fn current(dir: &Dir, own: &BTreeMap<String, PathBuf>, programs: &dyn Programs) -> Ident {
    Ident::current(dir.path(), own, Some("S".to_owned()), programs).expect("ident")
}

#[test]
fn this_build_is_told_with_its_own_tools_and_its_platform() {
    let host: &dyn Programs = &Host;
    let dir = Dir::of("versions-own", &[("bin", "abc")]);
    let own = [("mine".to_owned(), dir.path().join("bin"))].into();
    let ident = current(&dir, &own, host);
    let sum = format!(" mine={}", sha256_hex(b"abc"));
    assert!(ident.engine.ends_with(&sum), "{}", ident.engine);
    let bare = current(&dir, &BTreeMap::new(), host);
    assert!(BUILD.is_some() || bare.engine == "checkout S");
    assert_eq!(bare.engine + &sum, ident.engine);
    let os = host.ok("uname", &["-sr"], dir.path()).expect("uname");
    let target = fetch::host_target().expect("target");
    assert_eq!(ident.platform, format!("{target} {}", os.trim()));
}

#[test]
fn a_build_of_no_known_source_is_told_by_its_own_bytes() {
    let exe = std::env::current_exe().expect("exe");
    let sum = sha256_hex(&std::fs::read(exe).expect("bytes"));
    assert_eq!(program().expect("program"), format!("program {sum}"));
}

#[test]
fn a_probe_is_run_once_and_a_failed_one_is_its_exit_code() {
    let dir = Dir::of("versions-probe", &[]);
    let ident = current(&dir, &BTreeMap::new(), &*dir.programs);
    let count = "echo x >> n; wc -l < n";
    let toml = format!("run = \"x\"\nversions = [\"{count}\", \"echo no; exit 3\"]\n");
    let gate = gate("local/g", &toml);
    let want = [(count, "1"), ("echo no; exit 3", "exit 3")];
    let want: BTreeMap<_, _> = want.map(|(c, o)| (c.to_owned(), o.to_owned())).into();
    for _ in 0..2 {
        assert_eq!(ident.versions(&gate, (dir.path(), &*dir.programs)), want);
    }
}

#[test]
fn a_gate_s_tools_are_those_its_steps_name() {
    let dir = Dir::of("versions-tools", &[]);
    let ident = current(&dir, &BTreeMap::new(), &*dir.programs);
    ident
        .probes
        .borrow_mut()
        .insert("tool knip".to_owned(), "stub".to_owned());
    let steps = "[[step]]\ntool = \"knip\"\n[[step]]\nrun = \"{tool:farrier} x\"\n[[step]]\ncheck = \"docs\"\n";
    let farrier = fetch::pin("farrier").expect("pin");
    let want = [
        ("farrier".to_owned(), farrier),
        ("knip".to_owned(), "stub".to_owned()),
    ];
    let tools = ident.tools(&gate("local/g", steps)).expect("tools");
    assert_eq!(tools, want.into());
    assert!(
        ident
            .tools(&gate("local/g", "run = \"{tool:nope}\"\n"))
            .is_err()
    );
}
