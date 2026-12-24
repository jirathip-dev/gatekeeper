use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static MADE: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Dir(PathBuf);

impl Dir {
    pub(crate) fn of(name: &str, files: &[(&str, &str)]) -> Dir {
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("gk-{name}-{}-{n}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).expect("dir");
        let dir = Dir(dir);
        for (path, text) in files {
            dir.write(path, text);
        }
        dir
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let at = self.0.join(path);
        fs::create_dir_all(at.parent().expect("parent")).expect("dir");
        fs::write(&at, text).expect("file");
    }

    pub(crate) fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    pub(crate) fn remove(&self, path: &str) {
        fs::remove_file(self.0.join(path)).expect("removed");
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let all = [&who, args].concat();
        let out = crate::runner::ok("git", &all, &self.0).expect("git");
        out.trim().to_owned()
    }

    pub(crate) fn commit(&self, message: &str) -> String {
        self.git(&["init", "-q"]);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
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

pub(crate) fn lane(dir: &Dir) -> crate::run::RunCtx {
    crate::run::RunCtx::lane(dir.path(), &dir.path().join("cache"))
}
