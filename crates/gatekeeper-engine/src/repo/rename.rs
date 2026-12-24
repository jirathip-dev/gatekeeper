use std::collections::BTreeMap;

const ALL: usize = 60_000;

pub(super) type Text<'a> = (&'a str, &'a [u8]);

fn chunks(text: &[u8]) -> BTreeMap<&[u8], usize> {
    let mut found = BTreeMap::new();
    for line in text.split_inclusive(|b| *b == b'\n') {
        for chunk in line.chunks(64) {
            *found.entry(chunk).or_default() += chunk.len();
        }
    }
    found
}

pub(super) fn alike(old: &[u8], new: &[u8]) -> usize {
    if old == new {
        return ALL;
    }
    let (from, to) = (chunks(old), chunks(new));
    let shared = from.iter().filter_map(|(c, n)| Some(*n.min(to.get(c)?)));
    shared.sum::<usize>() * ALL / old.len().max(new.len())
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(super) fn pairs<'a>(gone: &[Text<'a>], made: &[Text<'a>]) -> BTreeMap<&'a str, &'a str> {
    let alone = |all: &[Text], path: &str| {
        let mut same = all.iter().filter(|(p, _)| base(p) == base(path));
        same.next().is_some() && same.next().is_none()
    };
    let mut scored = Vec::new();
    for (to, new) in made {
        for (from, old) in gone {
            let (score, named) = (alike(old, new), base(from) == base(to));
            let first = named && score >= ALL * 3 / 4 && alone(gone, from) && alone(made, to);
            if score * 2 >= ALL {
                scored.push((score == ALL, first, score, named, *from, *to));
            }
        }
    }
    scored.sort_by_key(|s| std::cmp::Reverse((s.0, s.1, s.2, s.3)));
    let mut found = BTreeMap::new();
    for (.., from, to) in scored {
        if !found.contains_key(to) && !found.values().any(|f| *f == from) {
            found.insert(to, from);
        }
    }
    found
}
