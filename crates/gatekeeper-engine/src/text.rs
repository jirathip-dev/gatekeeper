use std::collections::BTreeMap;
use std::path::Path;

pub(crate) fn ext(path: &str) -> &str {
    let ext = Path::new(path).extension();
    ext.and_then(|x| x.to_str()).unwrap_or_default()
}

pub(crate) fn within<'a>(dir: &str, path: &'a str) -> Option<&'a str> {
    match dir {
        "" | "." => Some(path),
        dir => path.strip_prefix(dir)?.strip_prefix('/'),
    }
}

pub(crate) fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub(crate) fn word(text: &str) -> &str {
    text.split(|c| !in_word(c)).next().unwrap_or_default()
}

pub(crate) fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

pub(crate) fn starts_tail(line: &str) -> bool {
    line.trim_start().starts_with("#[cfg(test)]")
}

pub(crate) fn numbered(keys: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let each = keys.map(|key| {
        let n = seen.entry(key.clone()).or_default();
        *n += 1;
        match *n {
            1 => key,
            n => format!("{key} #{n}"),
        }
    });
    each.collect()
}
