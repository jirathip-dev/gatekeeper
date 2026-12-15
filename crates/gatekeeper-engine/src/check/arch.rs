use crate::Result;
use crate::arch::{baseline, comments, config, frozen, generated, scan, seam};
use crate::baseline::Written;
use crate::run::CheckCx as Cx;

/// `.drover/arch.toml`'s layers, bans, seams, sizes, frozen, generated and shared files and comments; sizes and crossings in its baseline pass.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let Some(a) = config::load(cx.root)? else {
        cx.note
            .set(format!("no {}: nothing to check", config::PATH))
            .ok();
        return Ok(Vec::new());
    };
    let listed = baseline::read(cx.root, a.baseline());
    let scan = scan::scan(cx.root, &a, &listed);
    let (diff, was) = match cx.base {
        Some(b) => (frozen::diff(cx.root, b)?, frozen::at_base(cx.root, b)?),
        None => (Vec::new(), Vec::new()),
    };
    let added = cx.base.map(|_| diff.as_slice());
    let seams = seam::findings(cx.root, &a.seam, &scan.files, added)?;
    let mut bad = scan.bad;
    bad.extend(seams.gate);
    bad.extend(frozen::adds(&a, &was, &diff));
    bad.extend(generated::unsized_shared(&a));
    bad.extend(generated::stale(cx.root, &a)?);
    bad.extend(comments::found(cx.root, &a, &diff, &scan.files));
    let files = scan.files.len();
    let mut note = format!("arch: {files} files, {} findings", bad.len());
    for s in &seams.shadow {
        note = format!("{note}; {s}");
    }
    cx.note.set(note).ok();
    Ok(bad)
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    baseline::write(cx.root)
}
