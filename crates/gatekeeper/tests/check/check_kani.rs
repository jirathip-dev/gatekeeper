use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CONFIG: &str = "packs = []\nintegration = \"staging\"\npin = \"checkout\"\n";
const CARGO: &str = "[package]\nname = \"laws\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[lints.rust]\nunexpected_cfgs = { level = \"warn\", check-cfg = [\"cfg(kani)\"] }\n";
const LIB: &str = "pub fn clamp(x: u8) -> u8 {
    x.min(100)
}

#[cfg(kani)]
mod proofs {
    #[kani::proof]
    fn never_above_100() {
        assert!(super::clamp(kani::any()) <= 100);
    }

    #[kani::proof]
    fn never_above_50() {
        assert!(super::clamp(kani::any()) <= 50);
    }
}
";
const GATES: [(&str, &str); 3] = [
    ("law-true", "never_above_100"),
    ("law-false", "never_above_50"),
    ("law-gone", "gone"),
];

fn repo() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kani");
    if root.exists() {
        fs::remove_dir_all(&root).expect("clean");
    }
    fs::create_dir_all(root.join(".gatekeeper/gates")).expect("gates dir");
    fs::create_dir_all(root.join("src")).expect("src dir");
    fs::write(root.join(".gatekeeper/config.toml"), CONFIG).expect("config");
    fs::write(root.join("Cargo.toml"), CARGO).expect("manifest");
    fs::write(root.join("src/lib.rs"), LIB).expect("lib");
    for (gate, harness) in GATES {
        let text = format!(
            "about = \"{harness}\"\nfix = \"none\"\nbudget_secs = 600\nsetup = [\"rust\"]\nrun = \"{{tool:kani}} kani -p laws --exact --harness proofs::{harness} -Z concrete-playback --concrete-playback=print\"\n"
        );
        fs::write(root.join(format!(".gatekeeper/gates/{gate}.toml")), text).expect("gate");
    }
    root
}

fn cargo_bin() -> Vec<String> {
    let home = std::env::var_os("CARGO_HOME").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".cargo"),
        PathBuf::from,
    );
    let mut names: Vec<String> = fs::read_dir(home.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn rows(root: &Path) -> (i32, Vec<String>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_gatekeeper"))
        .arg("check")
        .current_dir(root)
        .env_remove("GATEKEEPER_JOB_START")
        .output()
        .expect("gatekeeper runs");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let rows = text
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let (status, gate) = (words.next()?, words.next()?);
            gate.starts_with("local/")
                .then(|| format!("{status} {gate}"))
        })
        .collect();
    (out.status.code().expect("exit code"), rows, text)
}

#[test]
#[ignore = "the gate local/kani runs it: it fetches the pinned Kani and its nightly toolchain"]
fn a_true_harness_is_green_a_false_one_red_with_its_counterexample_and_a_missing_one_red() {
    let root = repo();
    let before = cargo_bin();
    let (code, first, out) = rows(&root);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        first,
        [
            "FAIL local/law-false",
            "FAIL local/law-gone",
            "ok local/law-true"
        ],
        "{out}"
    );
    let log = |gate: &str| {
        fs::read_to_string(root.join(format!("target/gatekeeper/local-{gate}.log"))).expect("log")
    };
    let falsified = log("law-false");
    assert!(
        falsified.contains("Failed Checks: assertion failed: super::clamp(kani::any()) <= 50"),
        "{falsified}"
    );
    assert!(
        falsified.contains("Concrete playback unit test for `proofs::never_above_50`"),
        "{falsified}"
    );
    let gone = log("law-gone");
    assert!(
        gone.contains("Failed to match the following harness(es):"),
        "{gone}"
    );
    let report = crate::support::report(&root);
    assert!(report["proofs"]["head"].is_null());
    let gates = &report["jobs"][0]["gates"];
    assert_eq!(gates[0]["proof"]["status"], "failed");
    assert_eq!(gates[1]["proof"]["status"], "failed");
    assert_eq!(gates[2]["proof"]["status"], "verified");
    assert_eq!(
        gates[2]["proof"]["harnesses"],
        serde_json::json!(["proofs::never_above_100"])
    );
    assert_eq!(gates[2]["proof"]["law"], false);
    let (again, second, out) = rows(&root);
    assert_eq!((again, second), (code, first), "{out}");
    assert_eq!(cargo_bin(), before);
}
