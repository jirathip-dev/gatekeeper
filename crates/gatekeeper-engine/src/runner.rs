use crate::{Error, Result};
use std::fs::File;
use std::io::Write as _;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub(crate) type Env = [(String, String)];

/// How a started process ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Exit(i32),
    Timeout,
}

fn start(program: &Path, args: &[String], cwd: &Path, env: &Env, log: &File) -> Result<Command> {
    let end = || log.try_clone().map_err(|e| Error(e.to_string()));
    let mut command = Command::new(program);
    command.args(args).envs(env.iter().map(|(k, v)| (k, v)));
    command.current_dir(cwd).stdin(Stdio::null());
    command.stdout(end()?).stderr(end()?);
    Ok(command)
}

pub(crate) fn logged(
    (program, env): (&Path, &Env),
    args: &[String],
    cwd: &Path,
    log: &mut File,
    deadline: Instant,
) -> Result<Ended> {
    let failed = |e: std::io::Error| Error(e.to_string());
    writeln!(log, "$ {} {}", program.display(), args.join(" ")).map_err(failed)?;
    let mut child = start(program, args, cwd, env, log)?
        .spawn()
        .map_err(|e| Error::at(program, e))?;
    let ended = until(&mut child, deadline)?;
    if ended == Ended::Timeout {
        child.kill().map_err(failed)?;
        child.wait().map_err(failed)?;
        writeln!(log, "killed: over five times the budget").map_err(failed)?;
    }
    Ok(ended)
}

pub(crate) fn within(limit: Duration) -> Instant {
    Instant::now() + limit
}

fn until(child: &mut Child, deadline: Instant) -> Result<Ended> {
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| Error(e.to_string()))? {
            return Ok(Ended::Exit(status.code().unwrap_or(-1)));
        }
        if Instant::now() >= deadline {
            return Ok(Ended::Timeout);
        }
        sleep(pause);
        pause = pause.saturating_mul(2).min(Duration::from_millis(50));
    }
}

pub(crate) fn capped(
    (program, args): (&str, &[String]),
    (cwd, env): (&Path, &Env),
    log: &Path,
    deadline: Instant,
) -> Result<Ended> {
    let out = File::create(log).map_err(|e| Error::at(log, e))?;
    let mut child = start(Path::new(program), args, cwd, env, &out)?
        .process_group(0)
        .spawn()
        .map_err(|e| Error(format!("{program}: {e}")))?;
    let ended = until(&mut child, deadline)?;
    if ended == Ended::Timeout {
        let group = format!("-{}", child.id());
        let mut kill = Command::new("kill");
        stop(&mut child, kill.args(["-KILL", "--", &group]))?;
    }
    Ok(ended)
}

fn stop(child: &mut Child, group_kill: &mut Command) -> Result<()> {
    let group_killed = group_kill.status();
    child.kill().map_err(|e| Error(e.to_string()))?;
    child.wait().map_err(|e| Error(e.to_string()))?;
    group_killed.map_err(|e| Error(format!("kill -{}: {e}", child.id())))?;
    Ok(())
}

pub(crate) fn shell(
    line: &str,
    (cwd, env, args): (&Path, &Env, &[String]),
    log: &mut File,
    deadline: Instant,
) -> Result<Ended> {
    let mut all = vec!["-c".to_owned(), line.to_owned(), "sh".to_owned()];
    all.extend_from_slice(args);
    logged((Path::new("sh"), env), &all, cwd, log, deadline)
}

pub(crate) fn attached(program: &str, args: &[String], cwd: &Path) -> Result<i32> {
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| Error(format!("{program}: {e}")))?;
    Ok(status.code().unwrap_or(-1))
}

pub(crate) fn capture(program: &str, args: &[&str], cwd: &Path) -> Result<Output> {
    capture_with(program, args, cwd, &[])
}

pub(crate) fn capture_with(program: &str, args: &[&str], cwd: &Path, env: &Env) -> Result<Output> {
    Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error(format!("{program}: {e}")))
}

pub(crate) fn ok(program: &str, args: &[&str], cwd: &Path) -> Result<String> {
    let out = capture(program, args, cwd)?;
    if out.status.success() {
        return Ok(stdout(&out));
    }
    Err(Error(format!(
        "{program} {}: {}",
        args.join(" "),
        stderr(&out)
    )))
}

pub(crate) fn sh(line: &str, cwd: &Path) -> Result<Output> {
    capture("sh", &["-c", line], cwd)
}

pub(crate) fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub(crate) fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_owned()
}

pub(crate) fn said(out: &Output) -> String {
    stdout(out) + &String::from_utf8_lossy(&out.stderr)
}

pub(crate) fn last_line(text: &str) -> Option<&str> {
    let last = text.lines().rev().find(|l| !l.trim().is_empty());
    last.map(str::trim)
}

pub(crate) fn failed(name: &str, out: &Output) -> Error {
    Error(format!("{name} exited {}: {}", out.status, stderr(out)))
}

pub(crate) fn found(name: &str, out: &Output, findings: Vec<String>) -> Result<Vec<String>> {
    if findings.is_empty() && !out.status.success() {
        return Err(failed(name, out));
    }
    Ok(findings)
}

pub(crate) fn report(name: &str, out: &Output) -> Result<serde_json::Value> {
    serde_json::from_slice(&out.stdout)
        .map_err(|e| Error(format!("{name} printed no report ({e}): {}", stderr(out))))
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    ok(
        "git",
        &[&["-c", "core.quotePath=false"], args].concat(),
        root,
    )
}

pub(crate) fn listed(root: &Path, args: &[&str]) -> Result<Vec<String>> {
    let out = git(root, &[&["ls-files", "-z"], args].concat())?;
    let files = out.split('\0').filter(|f| !f.is_empty());
    Ok(files.map(str::to_owned).collect())
}

pub(crate) const PRESENT: [&str; 3] = ["--cached", "--others", "--exclude-standard"];

pub(crate) fn changes(root: &Path, args: &[&str]) -> Result<Vec<(String, String)>> {
    let named = ["diff", "-z", "--name-status", "--no-renames"];
    let diff = git(root, &[&named, args].concat())?;
    let mut fields = diff.split('\0').map(str::to_owned);
    let each = std::iter::from_fn(|| fields.next().zip(fields.next()));
    Ok(each.collect())
}

pub(crate) fn show(root: &Path, rev: &str, path: &str) -> Option<String> {
    git(root, &["show", &format!("{rev}:{path}")]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_is_stopped_and_waited_for_when_the_group_kill_cannot_start() {
        let mut child = Command::new("cat")
            .stdin(Stdio::piped())
            .spawn()
            .expect("cat");
        let err = stop(&mut child, &mut Command::new("/no/such/kill")).unwrap_err();
        assert!(err.0.starts_with("kill -"), "{}", err.0);
        let ended = child.try_wait().expect("try_wait");
        assert!(ended.is_some_and(|s| !s.success()), "{ended:?}");
    }

    fn soon() -> Instant {
        within(Duration::from_secs(30))
    }

    #[test]
    fn an_attached_program_s_exit_code_is_told_and_a_killed_one_s_is_minus_one() {
        let here = Path::new(".");
        let code = |line: &str| attached("sh", &["-c".to_owned(), line.to_owned()], here);
        for (line, want) in [("exit 0", 0), ("exit 7", 7), ("kill -KILL $$", -1)] {
            assert_eq!(code(line).expect(line), want, "{line}");
        }
        assert!(attached("/no/such/program", &[], here).is_err());
    }

    #[test]
    fn a_step_s_line_output_and_end_are_logged() {
        let dir = crate::testing::Dir::of("runner-log", &[]);
        let path = dir.path().join("log");
        let mut log = File::create(&path).expect("log");
        let env = [("SAID".to_owned(), "hi".to_owned())];
        let args = ["a b".to_owned()];
        let at = (dir.path(), &env[..], &args[..]);
        let line = "echo \"$SAID $1\"; echo err >&2; exit 3";
        let ended = shell(line, at, &mut log, soon()).expect("ran");
        assert_eq!(ended, Ended::Exit(3));
        let ended = shell("kill -KILL $$", at, &mut log, soon()).expect("ran");
        assert_eq!(ended, Ended::Exit(-1));
        let ended = shell("exec sleep 30", at, &mut log, within(Duration::ZERO)).expect("ran");
        assert_eq!(ended, Ended::Timeout);
        let want = format!(
            "$ sh -c {line} sh a b\nhi a b\nerr\n$ sh -c kill -KILL $$ sh a b\n\
             $ sh -c exec sleep 30 sh a b\nkilled: over five times the budget\n"
        );
        assert_eq!(dir.read("log"), Some(want));
    }

    #[test]
    fn a_capped_program_s_whole_group_ends_at_its_deadline() {
        let dir = crate::testing::Dir::of("runner-cap", &[]);
        let run = |line: &str, deadline: Instant| {
            let args = ["-c".to_owned(), line.to_owned()];
            let log = dir.path().join("log");
            capped(("sh", &args), (dir.path(), &[]), &log, deadline).expect("ran")
        };
        assert_eq!(run("echo out; exit 4", soon()), Ended::Exit(4));
        assert_eq!(dir.read("log").as_deref(), Some("out\n"));
        let past = within(Duration::from_millis(300));
        let line = "sleep 30 & echo $! > child; wait";
        assert_eq!(run(line, past), Ended::Timeout);
        let child = dir.read("child").expect("child");
        let alive = || ok("ps", &["-o", "stat=", "-p", child.trim()], dir.path());
        let gone = (0..200).any(|_| {
            sleep(Duration::from_millis(10));
            alive().map_or(true, |stat| stat.trim().starts_with('Z'))
        });
        assert!(gone, "{child}");
    }

    #[test]
    fn a_failed_short_command_says_its_line_and_its_error() {
        let here = Path::new(".");
        assert_eq!(ok("sh", &["-c", "echo out"], here).expect("ok"), "out\n");
        let err = ok("sh", &["-c", "echo why >&2; exit 2"], here).expect_err("fails");
        assert_eq!(err.0, "sh -c echo why >&2; exit 2: why");
    }
}
