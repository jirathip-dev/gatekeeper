use crate::programs::Programs;
use crate::{Error, Result, fs, packs};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// `packs/<pack>/tools/<tool>.toml`: one pinned version, an executable or archive per target, or npm tarballs.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ToolFile {
    Binary(BinaryTool),
    Node(NodeTool),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BinaryTool {
    pub version: String,
    #[serde(default)]
    pub asset: BTreeMap<String, Asset>,
    #[serde(default)]
    pub build: Option<Build>,
    #[serde(default)]
    pub setup: Option<String>,
}

/// `[build]`: a tool with no upstream binary, built once per version by `scripts/tools.sh` into `$OUT`, given `$VERSION` and the checkout in `$REPO_ROOT`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub targets: Vec<String>,
    pub budget_minutes: u32,
    pub bin: String,
    pub script: String,
}

/// npm tarballs laid out as one flat `node_modules`; `bin` is the script under it, run by its `node` shebang.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeTool {
    pub version: String,
    pub bin: String,
    pub package: Vec<Package>,
}

/// A download checked against its sha256; `bin` is the executable's path inside a `.tar.gz`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub bin: Option<String>,
}

/// One npm tarball, unpacked to `node_modules/<name>`; with a `target`, only on that target.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub target: Option<String>,
}

#[must_use]
pub fn host_target() -> Option<&'static str> {
    target_of(std::env::consts::ARCH, std::env::consts::OS)
}

fn target_of(arch: &str, os: &str) -> Option<&'static str> {
    match (arch, os) {
        ("x86_64", "linux") => Some("x86_64-unknown-linux-gnu"),
        ("aarch64", "linux") => Some("aarch64-unknown-linux-gnu"),
        ("aarch64", "macos") => Some("aarch64-apple-darwin"),
        _ => None,
    }
}

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .filter_map(|n| char::from_digit(u32::from(n), 16))
        .collect()
}

impl ToolFile {
    #[must_use]
    pub fn version(&self) -> &str {
        match self {
            ToolFile::Binary(t) => &t.version,
            ToolFile::Node(t) => &t.version,
        }
    }
}

pub(crate) fn parse(path: &str, text: &str) -> Result<ToolFile> {
    toml::from_str(text).map_err(|e| Error(format!("{path}: {e}")))
}

pub(crate) fn named_in(line: &str) -> impl Iterator<Item = &str> {
    line.split("{tool:")
        .skip(1)
        .filter_map(|rest| Some(rest.split_once('}')?.0))
}

impl NodeTool {
    fn wanted(&self, target: &str) -> impl Iterator<Item = &Package> {
        let packages = self.package.iter();
        packages.filter(move |p| p.target.as_deref().is_none_or(|t| t == target))
    }
}

fn parsed(name: &str) -> Result<(ToolFile, &'static str)> {
    let (path, text) =
        packs::tool_file(name).ok_or_else(|| Error(format!("no pinned tool `{name}`")))?;
    let file = parse(path, text)?;
    let target = host_target().ok_or_else(|| Error("no pinned tools for this platform".into()))?;
    Ok((file, target))
}

pub(crate) fn pin(name: &str) -> Result<String> {
    let (file, target) = parsed(name)?;
    let shas: Vec<&str> = match &file {
        ToolFile::Binary(f) => vec![f.asset.get(target).map_or("", |a| &a.sha256)],
        ToolFile::Node(f) => f.wanted(target).map(|p| p.sha256.as_str()).collect(),
    };
    Ok([&[file.version()], &shas[..]].concat().join(" "))
}

/// Where fetched tools are kept, and what starts curl, tar and a tool's setup.
pub type Shelf<'a> = (&'a Path, &'a dyn Programs);

pub(crate) fn tool(name: &str, shelf: Shelf) -> Result<PathBuf> {
    let (file, target) = parsed(name)?;
    match file {
        ToolFile::Binary(file) => {
            let asset = file.asset.get(target);
            let asset = asset
                .ok_or_else(|| Error(format!("{name} {}: no asset for {target}", file.version)))?;
            asset_path(asset, file.setup.as_deref(), shelf)
        }
        ToolFile::Node(file) => node_path(&file, target, shelf),
    }
}

pub(crate) fn resolve(
    name: &str,
    shelf: Shelf,
    own: &BTreeMap<String, PathBuf>,
) -> Result<PathBuf> {
    own.get(name)
        .map_or_else(|| tool(name, shelf), |path| Ok(path.clone()))
}

pub(crate) fn curl(url: &str, to: &Path, programs: &dyn Programs) -> Result<()> {
    let dest = to.to_string_lossy();
    let args = ["-sSfL", "-o", &dest, url];
    programs.ok("curl", &args, Path::new(".")).map(drop)
}

type Pinned<'a> = (&'a str, &'a str);

fn download((url, sha256): Pinned, to: &Path, programs: &dyn Programs) -> Result<()> {
    curl(url, to, programs)?;
    let got = sha256_hex(&std::fs::read(to).map_err(|e| Error::at(to, e))?);
    if got != sha256 {
        fs::remove_file(to)?;
        return Err(Error(format!(
            "{url}: sha256 {got}, pinned {sha256}: refused"
        )));
    }
    Ok(())
}

fn unpack(pinned: Pinned, into: &Path, more: &[&str], programs: &dyn Programs) -> Result<()> {
    let tgz = into.with_extension("tgz");
    fs::dir(into)?;
    download(pinned, &tgz, programs)?;
    let (from, to) = (tgz.to_string_lossy(), into.to_string_lossy());
    let args = [&["-xzf", &from, "-C", &to], more].concat();
    programs.ok("tar", &args, Path::new("."))?;
    fs::remove_file(&tgz)
}

fn alone() -> MutexGuard<'static, ()> {
    static FETCHING: Mutex<()> = Mutex::new(());
    FETCHING.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Work {
    path: PathBuf,
    _held: File,
}

impl Work {
    fn begin(tools: &Path, dir: &Path) -> Result<Work> {
        fs::dir(tools)?;
        let _turn = fs::lock(tools)?;
        for left in fs::named(tools, "work") {
            if let Some(_dead) = fs::unheld(&left) {
                fs::remove(&left).ok();
            }
        }
        let pid = std::process::id();
        let mut names = (0_u32..).map(|n| dir.with_extension(format!("{pid}-{n}.work")));
        let path = names.find(|p| !p.exists()).unwrap_or_default();
        fs::dir(&path)?;
        let held = fs::lock(&path)?;
        Ok(Work { path, _held: held })
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        fs::remove(&self.path).ok();
    }
}

fn installed(dir: &Path, bin: &str, lay: impl FnOnce(&Path) -> Result<()>) -> Result<PathBuf> {
    let _alone = alone();
    let ready = dir.join(bin);
    if ready.is_file() {
        return Ok(ready);
    }
    let tools = dir.parent().unwrap_or(dir);
    let work = Work::begin(tools, dir)?;
    let tree = work.path.join("tree");
    fs::dir(&tree)?;
    lay(&tree)?;
    fs::executable(&tree.join(bin))?;
    let _turn = fs::lock(tools)?;
    if !ready.is_file() {
        fs::remove(dir)?;
        fs::rename(&tree, dir)?;
    }
    Ok(ready)
}

/// # Errors
pub fn node_path(tool: &NodeTool, target: &str, (cache, programs): Shelf) -> Result<PathBuf> {
    let pins: Vec<&str> = tool.wanted(target).map(|p| p.sha256.as_str()).collect();
    let dir = cache.join("tools");
    let dir = dir.join(sha256_hex(pins.join("\n").as_bytes()));
    installed(&dir, &format!("node_modules/{}", tool.bin), |tree| {
        tool.wanted(target).try_for_each(|p| {
            let into = tree.join("node_modules").join(&p.name);
            unpack(
                (&p.url, &p.sha256),
                &into,
                &["--strip-components=1"],
                programs,
            )
        })
    })
}

/// # Errors
pub fn asset_path(asset: &Asset, setup: Option<&str>, (cache, programs): Shelf) -> Result<PathBuf> {
    let pinned = (&*asset.url, &*asset.sha256);
    let dir = cache.join("tools").join(&asset.sha256);
    let Some(bin) = &asset.bin else {
        return installed(&dir, "tool", |tree| {
            download(pinned, &tree.join("tool"), programs)
        });
    };
    installed(&dir, bin, |tree| {
        unpack(pinned, tree, &[], programs)?;
        setup.map_or(Ok(()), |script| {
            programs.ok("sh", &["-euc", script], tree).map(drop)
        })
    })
}

#[cfg(test)]
mod tests;
