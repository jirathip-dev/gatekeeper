use super::*;
use crate::testing::Dir;

const OLD: &str = "ci/tests/ratio.d/2026-12-25-100.toml";

fn held(ceiling: &str, raise: u32) -> Held {
    Held {
        raise: Reverse(raise),
        ceiling: ceiling.parse().expect("ceiling"),
    }
}

fn found(files: &[(&str, &str, u32)], new: &[&str], bodies: &str) -> Vec<String> {
    let each = files.iter();
    let each = each.map(|(p, c, raise)| ((*p).to_owned(), held(c, *raise)));
    let changes = new.iter().map(|p| ("A".to_owned(), (*p).to_owned()));
    let (files, changes): (Vec<_>, Vec<_>) = (each.collect(), changes.collect());
    let out = broken(&files, &changes, bodies).into_iter();
    out.map(|(p, why)| format!("{p}: {why}")).collect()
}

fn trailer(old: &str, new: &str) -> String {
    format!("Ratchet: test-health {old} → {new} (#456, q9)\n")
}

#[test]
fn the_newest_raise_counts_and_a_lower_file_is_written_under_it() {
    let files = [
        (OLD, "ceiling = 1.00\n"),
        ("ci/tests/ratio.d/b.toml", "ceiling = 1.35\nraise = 1\n"),
        ("ci/tests/ratio.d/c.toml", "ceiling = 1.30\nraise = 1\n"),
    ];
    let dir = Dir::of("ratio-raised", &files);
    let day = "2026-12-25".parse().expect("date");
    let lines = Lines { test: 9, src: 10 };
    let written = write(dir.path(), day, lines).expect("written");
    assert_eq!(written.note.as_deref(), Some("ceiling 1.00 (was 1.30)"));
    let text = dir.read("ci/tests/ratio.d/2026-12-25-100-raise-1.toml");
    assert_eq!(text.as_deref(), Some("ceiling = 1.00\nraise = 1\n"));
    assert_eq!(write(dir.path(), day, lines).expect("again").lines, 0);
    for bad in ["1.0", "-1", "\"1\""] {
        dir.write(OLD, &format!("ceiling = 1.00\nraise = {bad}\n"));
        let said = read(dir.path()).expect_err("no count").to_string();
        assert!(said.contains("100.toml: `raise` is no count"), "{said}");
    }
}

#[test]
fn a_raise_needs_its_own_numbers_in_a_trailer() {
    let files = [("old", "1.00", 0), ("new", "1.20", 1)];
    let refused = "new: a raise is the owner's decision: no commit carries `Ratchet: test-health 1.00 → 1.20 (#issue, q<N>)`";
    let good = trailer("1.00", "1.20");
    assert_eq!(found(&files, &["new"], &good), Vec::<String>::new());
    for bad in [
        String::new(),
        trailer("1.00", "1.25"),
        trailer("1.05", "1.20"),
        good.replace("test-health", "duplication"),
        good.replace(", q9", ""),
        good.replace(" →", ""),
    ] {
        assert_eq!(found(&files, &["new"], &bad), [refused], "{bad}");
    }
    let skipped = [("old", "1.00", 0), ("new", "1.20", 2)];
    let said = found(&skipped, &["new"], &good);
    assert_eq!(said, ["new: `raise = 2` follows no `raise = 1`"]);
}

#[test]
fn a_file_without_its_raise_is_refused_and_told_how_one_is_written() {
    let approved = trailer("1.00", "1.20");
    let over = [("old", "1.00", 0), ("new", "1.20", 0)];
    let want = "new: ceiling 1.20 is not under the base's ceiling 1.00: a ceiling only falls; a raise the owner approved has `raise = 1` in this file and a commit that carries `Ratchet: test-health 1.00 → 1.20 (#issue, q<N>)`";
    assert_eq!(found(&over, &["new"], &approved), [want]);
    let same = [("old", "1.00", 0), ("new", "1.00", 0)];
    let want = "new: ceiling 1.00 is not under the base's ceiling 1.00: a ceiling only falls";
    assert_eq!(found(&same, &["new"], ""), [want]);
    let stale = [("old", "1.00", 0), ("up", "1.30", 1), ("new", "1.10", 0)];
    let want = format!(
        "new: the base's ceiling 1.30 has `raise = 1`, so a file under an older raise does not count: write it again ({LOWER})"
    );
    assert_eq!(found(&stale, &["new"], ""), [want]);
}

#[test]
fn a_raised_ceiling_only_falls_until_the_next_raise() {
    let none = Vec::<String>::new();
    let after = |new| [("old", "1.00", 0), ("up", "1.30", 1), ("new", new, 1)];
    assert_eq!(found(&after("1.25"), &["new"], ""), none);
    assert_eq!(found(&after("1.35"), &["new"], "").len(), 1);
    let promoted = [
        ("old", "1.00", 0),
        ("up", "1.30", 1),
        ("down", "1.20", 1),
        ("again", "1.40", 2),
    ];
    let new = ["up", "down", "again"];
    let (first, second) = (trailer("1.00", "1.30"), trailer("1.20", "1.40"));
    assert_eq!(found(&promoted, &new, &format!("{first}{second}")), none);
    assert_eq!(found(&promoted, &new, &first).len(), 1);
}

#[test]
fn each_refused_file_is_told_its_own_ceiling() {
    let files = [("old", "1.00", 0), ("one", "1.20", 0), ("two", "1.30", 0)];
    let said = found(&files, &["one", "two"], "");
    let own = |said: &String, ceiling| said.contains(&format!(": ceiling {ceiling} is not under"));
    assert!(own(&said[0], "1.20") && own(&said[1], "1.30"), "{said:?}");
}
