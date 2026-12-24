use super::{folders, one};

const LONGEST: usize = 2;

fn table<T: Copy>(
    want: &[T],
    text: &[T],
    many: impl Fn(T) -> bool,
    fits: impl Fn(T, T) -> bool,
) -> bool {
    let mut row = [false; LONGEST + 1];
    row[0] = true;
    for w in want {
        let mut next = [false; LONGEST + 1];
        next[0] = row[0] && many(*w);
        for (i, t) in text.iter().enumerate() {
            next[i + 1] = if many(*w) {
                row[i + 1] || next[i]
            } else {
                row[i] && fits(*w, *t)
            };
        }
        row = next;
    }
    row[text.len()]
}

fn each_length<T: Copy>(want: [T; LONGEST], text: [T; LONGEST], check: impl Fn(&[T], &[T])) {
    for w in 0..=LONGEST {
        for t in 0..=LONGEST {
            check(&want[..w], &text[..t]);
        }
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn a_name_pattern_agrees_with_its_table() {
    each_length::<u8>(kani::any(), kani::any(), |want, text| {
        let fits = |w, t| w == b'?' || w == t;
        assert!(one(want, text) == table(want, text, |w| w == b'*', fits));
    });
}

fn same(want: &[u8], name: &[u8]) -> bool {
    want[0] == name[0]
}

fn part(words: [&'static str; 3], most: usize) -> &'static str {
    let at: usize = kani::any();
    kani::assume(at < most);
    words[at]
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::one, same)]
fn a_folder_pattern_agrees_with_its_table() {
    const WORDS: [&str; 3] = ["aa", "bb", "**"];
    let want = [part(WORDS, 3), part(WORDS, 3)];
    let dirs = [part(WORDS, 2), part(WORDS, 2)];
    let first = |s: &str| s.as_bytes()[0];
    each_length(want, dirs, |want, dirs| {
        let fits = |w, t| first(w) == first(t);
        assert!(folders(want, dirs) == table(want, dirs, |w| first(w) == b'*', fits));
    });
}
