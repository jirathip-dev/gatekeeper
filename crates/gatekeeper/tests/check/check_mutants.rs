use crate::support::{gk, repo};
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

const ON: &str = "packs = [\"rust\"]\nintegration = \"main\"\npin = \"checkout\"\n\n[rust.mutants]\npaths = [\"src/**\"]\ncap_secs = 1\n";
const ADD: &str = "src/lib.rs:3:7: replace + with - in add";
const ZERO: &str = "src/lib.rs:3:5: replace add -> u32 with 0";
const EAT: &str = "src/lib.rs:9:11: replace < with <= in eat";

fn path(root: &Path) -> String {
    let fake = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packs/rust/fixtures/_base/mutants-bin/cargo");
    let bin = root.join("bin");
    fs::create_dir_all(&bin).expect("bin");
    fs::copy(fake, bin.join("cargo")).expect("fake cargo");
    fs::set_permissions(bin.join("cargo"), fs::Permissions::from_mode(0o755)).expect("mode");
    format!("{}:/usr/bin:/bin", bin.display())
}

fn missed(root: &Path, lines: &[&str]) {
    fs::create_dir_all(root.join("fake")).expect("fake dir");
    let text = lines.iter().fold(String::new(), |t, l| t + l + "\n");
    fs::write(root.join("fake/missed.txt"), text).expect("missed");
}

#[test]
fn baseline_lists_every_survivor_first_then_only_drops_killed_ones_and_refuses_an_unfinished_run() {
    let root = repo("mutants-baseline", ON, &[]);
    let file = root.join(".gatekeeper/baseline/rust-mutants.txt");
    let path = path(&root);
    let env = [("PATH", path.as_str())];
    missed(&root, &[ADD, ZERO]);
    let (code, out) = gk(&root, &["baseline", "rust/mutants"], &env);
    assert_eq!(code, 0, "{out}");
    let both = "src/lib.rs: replace + with - in add\nsrc/lib.rs: replace add -> u32 with 0\n";
    assert_eq!(fs::read_to_string(&file).expect("list"), both);

    missed(&root, &[ZERO, EAT]);
    let (code, out) = gk(&root, &["baseline", "rust/mutants"], &env);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("new   src/lib.rs: replace < with <= in eat"),
        "{out}"
    );
    let shrunk = "src/lib.rs: replace add -> u32 with 0\n";
    assert_eq!(fs::read_to_string(&file).expect("list"), shrunk);

    missed(&root, &[]);
    let slow = [("PATH", path.as_str()), ("FAKE_SLOW", "1")];
    let (code, out) = gk(&root, &["baseline", "rust/mutants"], &slow);
    assert_ne!(code, 0, "{out}");
    assert!(
        out.contains("rust/mutants: the run did not finish (cap reached after 0 mutants in 1 s"),
        "{out}"
    );
    assert_eq!(fs::read_to_string(&file).expect("list"), shrunk);
}
