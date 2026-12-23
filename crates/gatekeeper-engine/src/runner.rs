use crate::{Error, Result};
use std::fs::File;
use std::io::Write as _;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How a started process ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Exit(i32),
    Timeout,
}

/// Runs `program args` in `cwd` with its output appended to `log`, killed at `deadline`.
pub fn logged(
    (program, env): (&Path, &[(String, String)]),
    args: &[String],
    cwd: &Path,
    log: &mut File,
    deadline: Instant,
) -> Result<Ended> {
    writeln!(log, "$ {} {}", program.display(), args.join(" "))
        .map_err(|e| Error(e.to_string()))?;
    let err = log.try_clone().map_err(|e| Error(e.to_string()))?;
    let out = log.try_clone().map_err(|e| Error(e.to_string()))?;
    let mut child = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| Error(format!("{}: {e}", program.display())))?;
    let ended = until(&mut child, deadline)?;
    if ended == Ended::Timeout {
        child.kill().map_err(|e| Error(e.to_string()))?;
        child.wait().map_err(|e| Error(e.to_string()))?;
        writeln!(log, "killed: over five times the budget").map_err(|e| Error(e.to_string()))?;
    }
    Ok(ended)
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
        pause = (pause * 2).min(Duration::from_millis(50));
    }
}

pub(crate) fn capped(
    (program, args): (&str, &[String]),
    (cwd, env): (&Path, &[(String, String)]),
    log: &Path,
    deadline: Instant,
) -> Result<Ended> {
    let out = File::create(log).map_err(|e| Error::at(log, e))?;
    let err = out.try_clone().map_err(|e| Error::at(log, e))?;
    let mut child = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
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

/// `sh -c line sh args…` in `cwd`, logged: `"$@"` in the line is `args`, one argument each.
pub fn shell(
    line: &str,
    (cwd, env, args): (&Path, &[(String, String)], &[String]),
    log: &mut File,
    deadline: Instant,
) -> Result<Ended> {
    let mut all = vec!["-c".to_owned(), line.to_owned(), "sh".to_owned()];
    all.extend_from_slice(args);
    logged((Path::new("sh"), env), &all, cwd, log, deadline)
}

/// Runs `program args` in `cwd` on the caller's terminal; its exit code.
pub fn attached(program: &str, args: &[String], cwd: &Path) -> Result<i32> {
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| Error(format!("{program}: {e}")))?;
    Ok(status.code().unwrap_or(-1))
}

/// Runs a short command and returns its output; no timeout, nothing logged.
pub fn capture(program: &str, args: &[&str], cwd: &Path) -> Result<Output> {
    capture_with(program, args, cwd, &[])
}

pub(crate) fn capture_with(
    program: &str,
    args: &[&str],
    cwd: &Path,
    env: &[(String, String)],
) -> Result<Output> {
    Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error(format!("{program}: {e}")))
}

/// Runs a short command and fails unless it exits 0.
pub fn ok(program: &str, args: &[&str], cwd: &Path) -> Result<String> {
    let out = capture(program, args, cwd)?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    Err(Error(format!(
        "{program} {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    )))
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
}
