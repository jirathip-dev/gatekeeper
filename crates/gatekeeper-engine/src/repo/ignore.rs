use crate::{Error, Result};
use gatekeeper_model::Glob;

struct Rule {
    glob: Glob,
    keep: bool,
    dir: bool,
}

#[derive(Default)]
pub(super) struct Rules(Vec<Rule>);

impl Rules {
    pub(super) fn read(&mut self, dir: &str, text: &str) -> Result<()> {
        let lines = text.lines().map(str::trim_end);
        for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (keep, rule) = line.strip_prefix('!').map_or((false, line), |r| (true, r));
            let (is_dir, rule) = rule.strip_suffix('/').map_or((false, rule), |r| (true, r));
            let anchored = rule.contains('/');
            let rule = rule.strip_prefix('/').unwrap_or(rule);
            let under = if anchored { "" } else { "**/" };
            let at = if dir.is_empty() { "" } else { "/" };
            let glob = Glob::try_from(format!("{dir}{at}{under}{rule}"));
            let glob = glob.ok().filter(|_| !rule.contains('['));
            let glob =
                glob.ok_or_else(|| Error(format!(".gitignore: `{line}` is not read here")))?;
            self.0.push(Rule {
                glob,
                keep,
                dir: is_dir,
            });
        }
        Ok(())
    }

    pub(super) fn ignores(&self, path: &str, is_dir: bool) -> bool {
        let mut last = self.0.iter().rev();
        let last = last.find(|r| (is_dir || !r.dir) && r.glob.matches(path));
        last.is_some_and(|r| !r.keep)
    }
}
