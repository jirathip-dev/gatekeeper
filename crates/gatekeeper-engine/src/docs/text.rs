use super::scope::Doc;
use crate::{Result, fs};
use std::path::Path;

#[derive(Default)]
pub(crate) struct Text {
    pub spans: Vec<String>,
    pub links: Vec<String>,
}

fn add(to: &mut Vec<String>, s: &str) {
    if !to.iter().any(|t| t == s) {
        to.push(s.to_owned());
    }
}

pub(crate) fn read(root: &Path, doc: &Doc) -> Result<Text> {
    let text = fs::read(&root.join(&doc.path))?;
    let (mut out, mut fence) = (Text::default(), false);
    for l in text.lines() {
        let edge = l.trim_start().starts_with("```");
        fence ^= edge;
        if fence || edge {
            continue;
        }
        for s in l.split('`').skip(1).step_by(2) {
            add(&mut out.spans, s);
        }
        let links = l.split("](").skip(1);
        for t in links.filter_map(|r| r.split([')', ' ', '#']).next()) {
            if !t.is_empty() && !t.contains(':') {
                add(&mut out.links, t);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::scope::Class;
    use crate::testing::Dir;

    #[test]
    fn spans_and_links_are_read_once_each_outside_code_blocks() {
        let text = "`a` and `b`, `a`\n[x](c.md) [y](c.md#d) [z](e.md \"t\") [w](#f)\n[u](https://g)\n```sh\n`no` [no](no.md)\n  ```\n`h`\n";
        let dir = Dir::of("doc-text", &[("a.md", text)]);
        let doc = |path: &str| Doc {
            path: path.into(),
            class: Class::Current,
        };
        let got = read(dir.path(), &doc("a.md")).expect("text");
        assert_eq!(got.spans, ["a", "b", "h"]);
        assert_eq!(got.links, ["c.md", "e.md"]);
        assert!(read(dir.path(), &doc("gone.md")).is_err());
    }
}
