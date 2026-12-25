use crate::baseline::Written;
use crate::ratchet::{folder, judge, reports};
use crate::repo::Files;
use crate::run::CheckCx as Cx;
use crate::{Result, arch, fs, packs, runner};
use gatekeeper_model::{CountName, Counted, DUPLICATION_IGNORED, DUPLICATION_STEP, Glob, PackId};
use std::path::Path;

type Format = (PackId, &'static str, &'static [&'static str]);

const FORMATS: [Format; 6] = [
    (PackId::Rust, "rust", &["rs"]),
    (PackId::Ts, "typescript", &["ts", "mts", "cts"]),
    (PackId::Ts, "tsx", &["tsx"]),
    (PackId::Ts, "javascript", &["js", "mjs", "cjs"]),
    (PackId::Ts, "jsx", &["jsx"]),
    (PackId::Swift, "swift", &["swift"]),
];

const IGNORE_START: &str = concat!("jscpd", ":ignore-start");

#[derive(Default)]
struct Scan {
    formats: Vec<&'static str>,
    exts: Vec<&'static str>,
    ignored: Vec<Glob>,
    findings: Vec<String>,
}

fn scan(cx: &Cx) -> Result<Scan> {
    let config = cx.config;
    let mut out = Scan::default();
    for (_, format, exts) in FORMATS.iter().filter(|(p, _, _)| config.packs.contains(p)) {
        out.formats.push(format);
        out.exts.extend(*exts);
    }
    let fixed = DUPLICATION_IGNORED
        .iter()
        .map(|g| Glob::try_from((*g).to_owned()));
    out.ignored = fixed.collect::<std::result::Result<_, String>>()?;
    out.ignored.extend(arch::config::generated(cx.root)?);
    let files = cx.repo.files(Files::Both)?;
    for g in &config.duplication.ignore.0 {
        if !files.iter().any(|f| g.matches(f)) {
            out.findings.push(format!(
                "[duplication.ignore] `{g}` matches no file: drop it"
            ));
        }
    }
    out.ignored
        .extend(config.duplication.ignore.0.iter().cloned());
    let read = files.iter().filter(|f| {
        let ext = Path::new(f).extension().and_then(|x| x.to_str());
        ext.is_some_and(|x| out.exts.contains(&x)) && !arch::any(&out.ignored, f)
    });
    for f in read {
        let text = fs::text(&cx.root.join(f));
        if text.contains(IGNORE_START) {
            out.findings.push(format!(
                "{f}: a {IGNORE_START} comment hides a clone from the count: delete it"
            ));
        }
    }
    Ok(out)
}

fn jscpd(cx: &Cx, scan: &Scan) -> Result<reports::Duplication> {
    if scan.formats.is_empty() {
        return Ok(reports::Duplication::default());
    }
    let dir = cx.scratch.join("jscpd");
    let settings = dir.join("jscpd.json");
    fs::write(
        &settings,
        packs::text("core/files/jscpd.json").unwrap_or_default(),
    )?;
    let report = dir.join("jscpd-report.json");
    fs::remove_file(&report)?;
    let ignored: Vec<String> = scan.ignored.iter().map(ToString::to_string).collect();
    let (settings, out) = (settings.to_string_lossy(), dir.to_string_lossy());
    let (formats, ignored) = (scan.formats.join(","), ignored.join(","));
    let args = [
        "--config", &settings, "--format", &formats, "--ignore", &ignored,
    ];
    let args = [&args[..], &["--output", &out, "--silent", "."]].concat();
    let run = cx.capture("jscpd", &args)?;
    if !run.status.success() {
        return Err(runner::failed("jscpd", &run));
    }
    reports::jscpd(&fs::read(&report)?)
}

pub(crate) fn measure(cx: &Cx) -> Result<(Counted, reports::Duplication, Vec<String>)> {
    let scan = scan(cx)?;
    let found = jscpd(cx, &scan)?;
    let counted = Counted {
        name: CountName::duplication(),
        n: found.duplicated_lines,
        step: DUPLICATION_STEP,
        unit: "duplicated lines",
        gate: "core/duplication",
    };
    Ok((counted, found, scan.findings))
}

/// Pinned jscpd over the repo's code with the pack's settings; its duplicated lines under the lowest ceiling in `ci/ratchet/duplication.d`.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let (counted, found, mut out) = measure(cx)?;
    let (lowest, ceiling) = folder::top(cx.root, &counted)?;
    out.extend(judge::ceiling(&counted, lowest));
    if lowest.is_some_and(|c| counted.n > c) {
        out.extend(found.clones.iter().cloned());
    }
    let (n, summary) = (counted.n, found.summary());
    cx.say(format!("{n} duplicated lines / {ceiling} ({summary})"));
    Ok(out)
}

/// # Errors
pub fn baseline(cx: &Cx) -> Result<Written> {
    let (counted, _, _) = measure(cx)?;
    folder::ceilings(cx.root, cx.facts.today, &[counted], "")
}
