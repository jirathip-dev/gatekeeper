use crate::text::numbered;

type Survivor = (String, u32, u32);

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
        Some((format!("{file}: {what}"), line, col))
    })
}

pub(crate) fn keys(missed: &str) -> Result<Vec<String>, String> {
    let lines = missed.lines().map(str::trim).filter(|l| !l.is_empty());
    let read = lines.map(|line| {
        parse(line).ok_or_else(|| format!("mutants.out/missed.txt: unreadable line: {line}"))
    });
    let mut survivors = read.collect::<Result<Vec<Survivor>, String>>()?;
    survivors.sort();
    Ok(numbered(survivors.into_iter().map(|(key, ..)| key)))
}
