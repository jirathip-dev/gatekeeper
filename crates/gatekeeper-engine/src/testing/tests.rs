use crate::programs::Programs;
use crate::repo::{Checkout, Memory};
use crate::run::{CheckCx, RunCtx};
use gatekeeper_model::Config;
use std::cell::OnceCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "../../tests/support/shell.rs"]
mod shell;
pub(crate) use shell::Shell;

static MADE: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Dir {
    path: PathBuf,
    pub(crate) repo: Arc<dyn Checkout>,
    pub(crate) programs: Arc<dyn Programs>,
}

impl Dir {
    pub(crate) fn of(name: &str, files: &[(&str, &str)]) -> Dir {
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("gk-{name}-{}-{n}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).expect("dir");
        let dir = Dir {
            repo: Arc::new(Memory::at(&dir)),
            programs: Arc::new(shell::Shell::default()),
            path: dir,
        };
        for (path, text) in files {
            dir.write(path, text);
        }
        dir
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let at = self.path.join(path);
        fs::create_dir_all(at.parent().expect("parent")).expect("dir");
        fs::write(&at, text).expect("file");
    }

    pub(crate) fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.path.join(path)).ok()
    }

    pub(crate) fn remove(&self, path: &str) {
        fs::remove_file(self.path.join(path)).expect("removed");
    }

    pub(crate) fn add(&self, path: &str) {
        self.repo.add(path).expect("added");
    }

    pub(crate) fn commit(&self, message: &str) -> String {
        self.repo.init("main").expect("init");
        self.add("");
        self.repo.save(message, false).expect("saved")
    }

    pub(crate) fn checked<T>(&self, config: Config, f: impl FnOnce(&CheckCx) -> T) -> T {
        let mut cx = lane(self);
        cx.config = config;
        f(&cx.check(self.path(), &OnceCell::new(), &[]))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.path).ok();
    }
}

pub(crate) fn gate(id: &str, file: &str) -> gatekeeper_model::Gate {
    let pack = "about = \"p\"\nplatform = \"any\"\n";
    let head = "about = \"a\"\nfix = \"f\"\nbudget_secs = 60\n";
    gatekeeper_model::Gate::from_file(
        id.to_owned().try_into().expect("id"),
        toml::from_str(&format!("{head}{file}")).expect("gate file"),
        &toml::from_str(pack).expect("pack file"),
    )
    .expect("gate")
}

pub(crate) fn lane(dir: &Dir) -> RunCtx {
    let mut cx = RunCtx::lane(dir.path(), &dir.path().join("cache"));
    cx.repo = dir.repo.clone();
    cx.programs = Arc::clone(&dir.programs);
    cx
}
