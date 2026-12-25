use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).expect("src").flatten();
    let each = entries
        .map(|e| e.path())
        .flat_map(|p| if p.is_dir() { sources(&p) } else { vec![p] });
    each.collect()
}

#[test]
fn a_crate_that_builds_no_unit_tests_has_none_in_its_source() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for entry in fs::read_dir(crates).expect("crates") {
        let folder = entry.expect("entry").path();
        let manifest = fs::read_to_string(folder.join("Cargo.toml")).expect("manifest");
        if !manifest.lines().any(|line| line == "test = false") {
            continue;
        }
        for path in sources(&folder.join("src")) {
            let text = fs::read_to_string(&path).expect("source");
            assert!(
                !text.contains("#[test]"),
                "{}: never runs; drop `test = false` from its crate's Cargo.toml",
                path.display()
            );
        }
    }
}
