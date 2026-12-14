struct Survivor {
    key: String,
    line: u32,
    col: u32,
}

fn number(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

fn parse(line: &str) -> Option<Survivor> {
    line.match_indices(':').find_map(|(at, _)| {
        let file = line.get(..at).filter(|f| !f.is_empty())?;
        let (l, rest) = line.get(at + 1..)?.split_once(':')?;
        let (c, what) = rest.split_once(": ")?;
        let (line, col) = (number(l)?, number(c)?);
        let what = Some(what.trim()).filter(|w| !w.is_empty())?;
        Some(Survivor {
            key: format!("{file}: {what}"),
            line,
            col,
        })
    })
}

pub(crate) fn keys(missed: &str) -> Result<Vec<String>, String> {
    let mut survivors = Vec::new();
    for line in missed.lines().filter(|l| !l.trim().is_empty()) {
        let read = parse(line.trim());
        survivors.push(
            read.ok_or_else(|| {
                format!("mutants.out/missed.txt: unreadable line: {}", line.trim())
            })?,
        );
    }
    survivors.sort_by(|a, b| (&a.key, a.line, a.col).cmp(&(&b.key, b.line, b.col)));
    let mut keys: Vec<String> = Vec::new();
    let mut twin = 1;
    for (i, s) in survivors.iter().enumerate() {
        let after = i.checked_sub(1).and_then(|p| survivors.get(p));
        twin = if after.is_some_and(|p| p.key == s.key) {
            twin + 1
        } else {
            1
        };
        keys.push(match twin {
            1 => s.key.clone(),
            n => format!("{} #{n}", s.key),
        });
    }
    Ok(keys)
}
